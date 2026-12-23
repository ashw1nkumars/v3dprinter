//! Binary glTF 2.0: positions, normals and indices in one buffer.
//! The root node scales millimetres to metres and turns Z-up into glTF's Y-up.

use crate::math::Vec3;
use crate::mesh::Mesh;
use serde_json::json;

/// Area-weighted vertex normals.
fn vertex_normals(mesh: &Mesh) -> Vec<[f32; 3]> {
    let mut acc = vec![Vec3::ZERO; mesh.positions.len()];
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let [a, b, c] = mesh.triangle_points(t);
        let n = (b - a).cross(c - a);
        for &i in tri {
            acc[i as usize] = acc[i as usize] + n;
        }
    }
    acc.into_iter()
        .map(|n| {
            let n = n.normalized();
            [n.x as f32, n.y as f32, n.z as f32]
        })
        .collect()
}

pub fn write(mesh: &Mesh) -> Vec<u8> {
    let normals = vertex_normals(mesh);
    let mut bin: Vec<u8> = Vec::new();
    for p in &mesh.positions {
        for v in p {
            bin.extend_from_slice(&v.to_le_bytes());
        }
    }
    let normals_at = bin.len();
    for n in &normals {
        for v in n {
            bin.extend_from_slice(&v.to_le_bytes());
        }
    }
    let indices_at = bin.len();
    for t in &mesh.triangles {
        for i in t {
            bin.extend_from_slice(&i.to_le_bytes());
        }
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let b = mesh.bounds().expect("validated meshes are not empty");
    let json = json!({
        "asset": {"version": "2.0", "generator": "v3dprinter"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{
            "mesh": 0,
            "name": "part",
            "scale": [0.001, 0.001, 0.001],
            "rotation": [-std::f64::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2]
        }],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2, "mode": 4}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": mesh.positions.len(), "type": "VEC3",
             "min": [b.min.x as f32, b.min.y as f32, b.min.z as f32],
             "max": [b.max.x as f32, b.max.y as f32, b.max.z as f32]},
            {"bufferView": 1, "componentType": 5126, "count": normals.len(), "type": "VEC3"},
            {"bufferView": 2, "componentType": 5125, "count": mesh.triangles.len() * 3, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": normals_at, "target": 34962},
            {"buffer": 0, "byteOffset": normals_at, "byteLength": indices_at - normals_at, "target": 34962},
            {"buffer": 0, "byteOffset": indices_at, "byteLength": mesh.triangles.len() * 12, "target": 34963}
        ],
        "buffers": [{"byteLength": bin.len()}]
    });
    let mut json_bytes = json.to_string().into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}
