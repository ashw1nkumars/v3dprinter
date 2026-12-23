use std::io::Read;
use v3d_core::{export, mesh_sdf, vec3, ExportError, Format, Mesh, MeshOptions, Sdf};

fn part() -> Mesh {
    let s = Sdf::cuboid(20.0, 12.0, 5.0, 0.0).difference(&Sdf::cylinder(2.0, 10.0));
    mesh_sdf(
        &s,
        &MeshOptions {
            cell_size: Some(0.5),
            ..MeshOptions::default()
        },
    )
    .unwrap()
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

#[test]
fn binary_stl_reads_back() {
    let m = part();
    let bytes = export(&m, Format::StlBinary).unwrap();
    let n = u32_at(&bytes, 80) as usize;
    assert_eq!(n, m.triangles.len());
    assert_eq!(bytes.len(), 84 + 50 * n);
    for (t, tri) in m.triangles.iter().enumerate() {
        let rec = 84 + 50 * t;
        let normal = vec3(
            f32_at(&bytes, rec) as f64,
            f32_at(&bytes, rec + 4) as f64,
            f32_at(&bytes, rec + 8) as f64,
        );
        assert!((normal.length() - 1.0).abs() < 1e-3 || normal.length() == 0.0);
        let [a, b, c] = m.triangle_points(t);
        assert!(
            (normal.dot((b - a).cross(c - a))) >= -1e-9,
            "facet normal disagrees with winding"
        );
        for (k, &i) in tri.iter().enumerate() {
            for axis in 0..3 {
                assert_eq!(
                    f32_at(&bytes, rec + 12 + 12 * k + 4 * axis),
                    m.positions[i as usize][axis]
                );
            }
        }
    }
}

#[test]
fn ascii_stl_reads_back() {
    let m = part();
    let text = String::from_utf8(export(&m, Format::StlAscii).unwrap()).unwrap();
    assert!(text.starts_with("solid") && text.trim_end().ends_with("endsolid v3dprinter"));
    assert_eq!(text.matches("facet normal").count(), m.triangles.len());
    let verts: Vec<[f32; 3]> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("vertex "))
        .map(|l| {
            let v: Vec<f32> = l.split_whitespace().map(|x| x.parse().unwrap()).collect();
            [v[0], v[1], v[2]]
        })
        .collect();
    assert_eq!(verts.len(), m.triangles.len() * 3);
    let first = m.triangles[0];
    assert_eq!(verts[0], m.positions[first[0] as usize]);
    assert_eq!(verts[2], m.positions[first[2] as usize]);
}

#[test]
fn threemf_has_the_required_parts() {
    let m = part();
    let bytes = export(&m, Format::ThreeMf).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut read = |name: &str| {
        let mut s = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
        s
    };
    assert!(read("[Content_Types].xml").contains("3dmanufacturing-3dmodel+xml"));
    assert!(read("_rels/.rels").contains("/3D/3dmodel.model"));
    let model = read("3D/3dmodel.model");
    assert!(model.contains("unit=\"millimeter\""));
    assert!(model.contains("http://schemas.microsoft.com/3dmanufacturing/core/2015/02"));
    assert_eq!(model.matches("<vertex ").count(), m.positions.len());
    assert_eq!(model.matches("<triangle ").count(), m.triangles.len());
    assert_eq!(model.matches("<item objectid=\"1\"").count(), 1);
    // every triangle index points at an existing vertex
    let max_index = model
        .lines()
        .filter_map(|l| l.trim().strip_prefix("<triangle "))
        .flat_map(|l| {
            l.split('"')
                .skip(1)
                .step_by(2)
                .map(|v| v.parse::<usize>().unwrap())
                .collect::<Vec<_>>()
        })
        .max()
        .unwrap();
    assert!(max_index < m.positions.len());
}

#[test]
fn glb_reads_back() {
    let m = part();
    let bytes = export(&m, Format::Glb).unwrap();
    assert_eq!(&bytes[0..4], b"glTF");
    assert_eq!(u32_at(&bytes, 4), 2);
    assert_eq!(u32_at(&bytes, 8) as usize, bytes.len());
    let json_len = u32_at(&bytes, 12) as usize;
    assert_eq!(&bytes[16..20], b"JSON");
    let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
    let bin_at = 20 + json_len;
    let bin_len = u32_at(&bytes, bin_at) as usize;
    assert_eq!(&bytes[bin_at + 4..bin_at + 8], b"BIN\0");
    let bin = &bytes[bin_at + 8..bin_at + 8 + bin_len];
    assert_eq!(bin_at + 8 + bin_len, bytes.len());
    assert_eq!(
        json["buffers"][0]["byteLength"].as_u64().unwrap() as usize,
        bin_len
    );

    let acc = &json["accessors"];
    assert_eq!(
        acc[0]["count"].as_u64().unwrap() as usize,
        m.positions.len()
    );
    assert_eq!(
        acc[1]["count"].as_u64().unwrap() as usize,
        m.positions.len()
    );
    assert_eq!(
        acc[2]["count"].as_u64().unwrap() as usize,
        m.triangles.len() * 3
    );
    for (i, p) in m.positions.iter().enumerate() {
        for (axis, v) in p.iter().enumerate() {
            assert_eq!(f32_at(bin, i * 12 + axis * 4), *v);
        }
    }
    let normals_at = json["bufferViews"][1]["byteOffset"].as_u64().unwrap() as usize;
    for i in 0..m.positions.len() {
        let n = vec3(
            f32_at(bin, normals_at + i * 12) as f64,
            f32_at(bin, normals_at + i * 12 + 4) as f64,
            f32_at(bin, normals_at + i * 12 + 8) as f64,
        );
        assert!((n.length() - 1.0).abs() < 1e-3);
    }
    let idx_at = json["bufferViews"][2]["byteOffset"].as_u64().unwrap() as usize;
    for (t, tri) in m.triangles.iter().enumerate() {
        for (k, &i) in tri.iter().enumerate() {
            assert_eq!(u32_at(bin, idx_at + (t * 3 + k) * 4), i);
        }
    }
    let b = m.bounds().unwrap();
    assert_eq!(acc[0]["min"][0].as_f64().unwrap() as f32, b.min.x as f32);
    assert_eq!(acc[0]["max"][2].as_f64().unwrap() as f32, b.max.z as f32);
}

#[test]
fn a_broken_mesh_is_never_written() {
    let mut m = part();
    m.triangles.pop();
    assert!(matches!(
        export(&m, Format::StlBinary),
        Err(ExportError::Invalid(_))
    ));
}
