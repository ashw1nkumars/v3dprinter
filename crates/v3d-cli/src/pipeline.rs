//! Source text to a validated mesh and its statistics. Shared by the CLI and the MCP server.

use serde_json::{json, Value};
use v3d_core::{mesh_sdf, mesh_stats, Mesh, MeshOptions, MeshStats, Sdf, Validation, PLA_DENSITY};
use v3d_lang::Diagnostic;

pub struct Built {
    pub sdf: Sdf,
    pub mesh: Mesh,
    pub validation: Validation,
    pub stats: MeshStats,
    /// Wall-clock time of the meshing step.
    pub mesh_ms: f64,
}

pub enum BuildError {
    Diagnostics(Vec<Diagnostic>),
    Mesh(String),
}

/// Compile and mesh. `cell` is the cell size in mm (default: derived from the part).
pub fn build(src: &str, cell: Option<f64>, density: f64) -> Result<Built, BuildError> {
    let program = v3d_lang::compile(src).map_err(BuildError::Diagnostics)?;
    let sdf = program.sdf;
    let started = std::time::Instant::now();
    let mut mesh = mesh_sdf(
        &sdf,
        &MeshOptions {
            cell_size: cell,
            ..MeshOptions::default()
        },
    )
    .map_err(|e| BuildError::Mesh(e.to_string()))?;
    // The language cuts every part at the plate, so the bottom is exactly z = 0.
    mesh.clamp_min_z(0.0);
    let mesh_ms = started.elapsed().as_secs_f64() * 1000.0;
    let validation = mesh.validate();
    let stats =
        mesh_stats(&mesh, density).ok_or_else(|| BuildError::Mesh("the mesh is empty".into()))?;
    Ok(Built {
        sdf,
        mesh,
        validation,
        stats,
        mesh_ms,
    })
}

pub const DEFAULT_DENSITY: f64 = PLA_DENSITY;

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn vec(v: v3d_core::Vec3) -> Value {
    json!([round(v.x), round(v.y), round(v.z)])
}

pub fn stats_json(b: &Built, density: f64) -> Value {
    let s = &b.stats;
    json!({
        "bbox": {"min": vec(s.bbox.min), "max": vec(s.bbox.max), "size": vec(s.bbox.size())},
        "volume_mm3": round(s.volume_mm3),
        "surface_area_mm2": round(s.surface_area_mm2),
        "centroid": vec(s.centroid),
        "mass_g": round(s.mass_g),
        "density_g_cm3": density,
        "triangles": s.triangles,
        "vertices": s.vertices,
        "watertight": b.validation.is_valid(),
        "euler_characteristic": b.validation.euler,
        "mesh_ms": round(b.mesh_ms),
        "problems": b.validation.problems(),
        "shells": b.validation.shells,
        "sealed_cavities": b.validation.sealed_cavities,
        "warnings": b.validation.warnings(),
    })
}

pub fn stats_text(b: &Built, density: f64) -> String {
    let s = &b.stats;
    let size = s.bbox.size();
    let mut out = format!(
        "bounding box   {:.2} x {:.2} x {:.2} mm\nvolume         {:.1} mm3\nsurface area   {:.1} mm2\nmass           {:.2} g at {} g/cm3\ncentroid       {:.2}, {:.2}, {:.2}\ntriangles      {}\nwatertight     {}\n",
        size.x,
        size.y,
        size.z,
        s.volume_mm3,
        s.surface_area_mm2,
        s.mass_g,
        density,
        s.centroid.x,
        s.centroid.y,
        s.centroid.z,
        s.triangles,
        if b.validation.is_valid() { "yes" } else { "no" },
    );
    out.push_str(&format!("shells         {}\n", b.validation.shells));
    for p in b.validation.problems() {
        out.push_str(&format!("problem        {p}\n"));
    }
    for w in b.validation.warnings() {
        out.push_str(&format!("warning        {w}\n"));
    }
    out
}

pub fn diagnostics_json(ds: &[Diagnostic]) -> Value {
    Value::Array(
        ds.iter()
            .map(|d| {
                json!({
                    "line": d.span.line,
                    "column": d.span.col,
                    "end_line": d.span.end_line,
                    "end_column": d.span.end_col,
                    "message": d.message,
                    "expected": d.expected,
                    "actual": d.actual,
                    "hint": d.hint,
                })
            })
            .collect(),
    )
}

/// `file:line:col: error: message`, the source line with a caret underline, then the hint.
pub fn diagnostic_text(name: &str, src: &str, d: &Diagnostic) -> String {
    let line_text = src.lines().nth(d.span.line as usize - 1).unwrap_or("");
    let width = if d.span.end_line == d.span.line {
        (d.span.end_col.saturating_sub(d.span.col)).max(1)
    } else {
        1
    };
    let gutter = d.span.line.to_string();
    let mut out = format!(
        "{name}:{}:{}: error: {}\n",
        d.span.line, d.span.col, d.message
    );
    out.push_str(&format!("{gutter} | {line_text}\n"));
    out.push_str(&format!(
        "{} | {}{}\n",
        " ".repeat(gutter.len()),
        " ".repeat(d.span.col as usize - 1),
        "^".repeat(width as usize)
    ));
    if let (Some(e), Some(a)) = (&d.expected, &d.actual) {
        out.push_str(&format!("  expected {e}, found {a}\n"));
    }
    if let Some(h) = &d.hint {
        out.push_str(&format!("  hint: {h}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_stats_for_a_simple_part() {
        let b = build("box(10, 20, 30)", None, DEFAULT_DENSITY)
            .ok()
            .unwrap();
        let j = stats_json(&b, DEFAULT_DENSITY);
        assert_eq!(j["watertight"], true);
        assert_eq!(j["euler_characteristic"], 2);
        assert!((j["volume_mm3"].as_f64().unwrap() - 6000.0).abs() < 10.0);
        assert!(stats_text(&b, DEFAULT_DENSITY).contains("watertight     yes"));
    }

    #[test]
    fn hollow_parts_and_separate_bodies_are_counted() {
        let hollow = build("sphere(r=10) |> shell(2)", None, DEFAULT_DENSITY)
            .ok()
            .unwrap();
        let j = stats_json(&hollow, DEFAULT_DENSITY);
        assert_eq!(
            (j["shells"].as_u64(), j["sealed_cavities"].as_u64()),
            (Some(2), Some(1))
        );
        assert!(j["warnings"][0]
            .as_str()
            .unwrap()
            .contains("sealed internal cavities"));
        assert!(stats_text(&hollow, DEFAULT_DENSITY).contains("warning"));
        let two = build("box(5) + (box(5) |> at(20))", None, DEFAULT_DENSITY)
            .ok()
            .unwrap();
        assert_eq!(stats_json(&two, DEFAULT_DENSITY)["shells"], 2);
    }

    #[test]
    fn diagnostics_render_with_a_caret_and_hint() {
        let src = "let a = 1\ncylinder(radius=4, h=10)";
        let Err(BuildError::Diagnostics(ds)) = build(src, None, DEFAULT_DENSITY) else {
            panic!("expected diagnostics")
        };
        let text = diagnostic_text("part.v3d", src, &ds[0]);
        assert!(text.starts_with("part.v3d:2:10: error: unknown argument `radius` for cylinder"));
        assert!(text.contains("2 | cylinder(radius=4, h=10)"));
        assert!(text.contains("  |          ^^^^^^"));
        assert!(text.contains("hint: did you mean `r` or `d`?"));
        assert_eq!(diagnostics_json(&ds)[0]["line"], 2);
    }

    #[test]
    fn empty_parts_are_a_mesh_error() {
        let r = build("box(5) & (box(5) |> at(50))", None, DEFAULT_DENSITY);
        assert!(matches!(r, Err(BuildError::Mesh(m)) if m.contains("empty")));
    }
}
