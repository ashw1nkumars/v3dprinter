use crate::math::Vec3;
use crate::mesh::Mesh;

fn facet_normal(mesh: &Mesh, t: usize) -> Vec3 {
    let [a, b, c] = mesh.triangle_points(t);
    (b - a).cross(c - a).normalized()
}

pub fn binary(mesh: &Mesh) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + mesh.triangles.len() * 50);
    let mut header = [0u8; 80];
    let tag = b"v3dprinter binary STL";
    header[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(mesh.triangles.len() as u32).to_le_bytes());
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let n = facet_normal(mesh, t);
        for v in [n.x, n.y, n.z] {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
        for &i in tri {
            for v in mesh.positions[i as usize] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

pub fn ascii(mesh: &Mesh) -> String {
    use std::fmt::Write;
    let mut s = String::from("solid v3dprinter\n");
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let n = facet_normal(mesh, t);
        let _ = writeln!(
            s,
            "  facet normal {:e} {:e} {:e}",
            n.x as f32, n.y as f32, n.z as f32
        );
        s.push_str("    outer loop\n");
        for &i in tri {
            let p = mesh.positions[i as usize];
            let _ = writeln!(s, "      vertex {:e} {:e} {:e}", p[0], p[1], p[2]);
        }
        s.push_str("    endloop\n  endfacet\n");
    }
    s.push_str("endsolid v3dprinter\n");
    s
}
