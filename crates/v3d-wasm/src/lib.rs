//! Browser bindings. State lives in the worker's single WASM instance: `compile` keeps the
//! current part, `mesh` meshes it, and the other calls read the result. Structured data crosses
//! the boundary as JSON strings and bulk data as typed arrays.

use serde_json::{json, Value};
use std::cell::RefCell;
use v3d_core::{
    cross_section, export, mesh_sdf, mesh_stats, Format, Mesh, MeshOptions, Sdf, PLA_DENSITY,
};
use wasm_bindgen::prelude::*;

#[derive(Default)]
struct State {
    sdf: Option<Sdf>,
    mesh: Option<Mesh>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn diagnostics_to_json(ds: &[v3d_lang::Diagnostic]) -> Value {
    Value::Array(
        ds.iter()
            .map(|d| {
                json!({
                    "line": d.span.line, "column": d.span.col,
                    "endLine": d.span.end_line, "endColumn": d.span.end_col,
                    "message": d.message, "expected": d.expected,
                    "actual": d.actual, "hint": d.hint,
                })
            })
            .collect(),
    )
}

/// Compile the source and keep the part. Returns the diagnostics as a JSON array (empty on
/// success).
#[wasm_bindgen]
pub fn compile(source: &str) -> String {
    let result = v3d_lang::compile(source);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.mesh = None;
        match result {
            Ok(p) => {
                s.sdf = Some(p.sdf);
                "[]".to_string()
            }
            Err(ds) => {
                s.sdf = None;
                diagnostics_to_json(&ds).to_string()
            }
        }
    })
}

fn mesh_part(sdf: &Sdf, cells: f64) -> Result<Mesh, String> {
    let opts = MeshOptions {
        cell_size: (cells > 0.0).then(|| sdf.bounds().size().max_elem() / cells),
        ..MeshOptions::default()
    };
    let mut mesh = mesh_sdf(sdf, &opts).map_err(|e| e.to_string())?;
    mesh.clamp_min_z(0.0);
    Ok(mesh)
}

/// Mesh the compiled part with `cells` cells along its longest side (0 for the default of
/// 160). Returns the statistics as JSON, or an error message.
#[wasm_bindgen]
pub fn mesh(cells: f64) -> Result<String, String> {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let sdf = s.sdf.clone().ok_or("nothing is compiled")?;
        let mesh = mesh_part(&sdf, cells)?;
        let validation = mesh.validate();
        let stats = mesh_stats(&mesh, PLA_DENSITY).ok_or("the mesh is empty")?;
        let (min, max, c) = (stats.bbox.min, stats.bbox.max, stats.centroid);
        let out = json!({
            "min": [min.x, min.y, min.z], "max": [max.x, max.y, max.z],
            "volumeMm3": stats.volume_mm3, "areaMm2": stats.surface_area_mm2,
            "massG": stats.mass_g, "centroid": [c.x, c.y, c.z],
            "triangles": stats.triangles, "vertices": stats.vertices,
            "watertight": validation.is_valid(), "problems": validation.problems(),
            "euler": validation.euler,
        });
        s.mesh = Some(mesh);
        Ok(out.to_string())
    })
}

/// Vertex positions of the last mesh, x y z per vertex.
#[wasm_bindgen]
pub fn positions() -> Vec<f32> {
    STATE.with(|s| {
        s.borrow()
            .mesh
            .as_ref()
            .map(|m| m.positions.iter().flatten().copied().collect())
            .unwrap_or_default()
    })
}

/// Triangle indices of the last mesh, three per triangle.
#[wasm_bindgen]
pub fn indices() -> Vec<u32> {
    STATE.with(|s| {
        s.borrow()
            .mesh
            .as_ref()
            .map(|m| m.triangles.iter().flatten().copied().collect())
            .unwrap_or_default()
    })
}

/// Cross-section at height `z` as JSON: `{area, loops}` with each loop a flat `[x, y, ...]`.
#[wasm_bindgen]
pub fn section(z: f64, cell: f64) -> Result<String, String> {
    STATE.with(|s| {
        let s = s.borrow();
        let sdf = s.sdf.as_ref().ok_or("nothing is compiled")?;
        let sec = cross_section(sdf, z, (cell > 0.0).then_some(cell));
        let loops: Vec<Vec<f64>> = sec
            .loops
            .iter()
            .map(|l| l.iter().flatten().copied().collect())
            .collect();
        Ok(json!({"z": z, "area": sec.area, "loops": loops}).to_string())
    })
}

/// The part as a file at full resolution: `stl`, `stl_ascii`, `3mf` or `glb`. The preview
/// mesh may be coarser, so the part is meshed again. Refuses an invalid mesh.
#[wasm_bindgen(js_name = exportMesh)]
pub fn export_mesh(format: &str) -> Result<Vec<u8>, String> {
    let format = match format {
        "stl" => Format::StlBinary,
        "stl_ascii" => Format::StlAscii,
        "3mf" => Format::ThreeMf,
        "glb" => Format::Glb,
        other => return Err(format!("unknown format `{other}`")),
    };
    STATE.with(|s| {
        let s = s.borrow();
        let sdf = s.sdf.as_ref().ok_or("nothing is compiled")?;
        export(&mesh_part(sdf, 0.0)?, format).map_err(|e| e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compile_mesh_section_and_export_round_trip() {
        assert_eq!(compile("box(10, 10, 10) - cylinder(d=4, h=20)"), "[]");
        let stats: Value = serde_json::from_str(&mesh(24.0).unwrap()).unwrap();
        assert_eq!(stats["watertight"], true);
        assert_eq!(
            positions().len(),
            stats["vertices"].as_u64().unwrap() as usize * 3
        );
        assert_eq!(
            indices().len(),
            stats["triangles"].as_u64().unwrap() as usize * 3
        );
        let sec: Value = serde_json::from_str(&section(5.0, 0.5).unwrap()).unwrap();
        assert_eq!(sec["loops"].as_array().unwrap().len(), 2);
        assert!(export_mesh("stl").unwrap().len() > 84);
        assert!(export_mesh("obj").is_err());
    }

    #[test]
    fn diagnostics_come_back_as_json_and_clear_the_part() {
        let d: Value = serde_json::from_str(&compile("cylinder(radius=3, h=1)")).unwrap();
        assert_eq!(d[0]["line"], 1);
        assert!(d[0]["hint"].as_str().unwrap().contains("did you mean"));
        assert!(mesh(0.0).is_err());
        assert!(positions().is_empty());
    }
}
