//! Every file in `examples/` compiles, meshes at a coarse resolution and is a valid, welded,
//! closed 2-manifold.

use std::path::PathBuf;
use v3d_core::{export, mesh_sdf, Format, MeshOptions};

fn examples() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut found: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "v3d"))
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read_to_string(e.path()).unwrap(),
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn the_gallery_has_about_ten_parts() {
    assert!(examples().len() >= 10, "{}", examples().len());
}

#[test]
fn every_example_meshes_to_a_valid_welded_manifold() {
    for (name, src) in examples() {
        let sdf = v3d_lang::compile(&src)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"))
            .sdf;
        let extent = sdf.bounds().size().max_elem();
        let opts = MeshOptions {
            cell_size: Some(extent / 64.0),
            ..MeshOptions::default()
        };
        let mesh = mesh_sdf(&sdf, &opts).unwrap_or_else(|e| panic!("{name}: {e}"));
        let v = mesh.validate();
        assert!(v.is_valid(), "{name}: {:?}", v.problems());
        assert_eq!(v.merged_defects, 0, "{name}");
        assert!(
            mesh.bounds().unwrap().min.z >= -0.1,
            "{name} reaches below the plate"
        );
        assert!(export(&mesh, Format::StlBinary).is_ok(), "{name}");
    }
}

#[test]
fn single_body_examples_have_one_shell_and_no_hidden_cavity() {
    for (name, src) in examples() {
        let sdf = v3d_lang::compile(&src).unwrap().sdf;
        let extent = sdf.bounds().size().max_elem();
        let mesh = mesh_sdf(
            &sdf,
            &MeshOptions {
                cell_size: Some(extent / 64.0),
                ..MeshOptions::default()
            },
        )
        .unwrap();
        let v = mesh.validate();
        let expected = if name == "enclosure-box.v3d" { 2 } else { 1 };
        assert_eq!((v.shells, v.sealed_cavities), (expected, 0), "{name}");
    }
}

#[test]
fn built_examples_rest_exactly_on_the_plate_without_degenerate_triangles() {
    for (name, src) in examples() {
        let built = match v3d_cli::pipeline::build(&src, None, v3d_core::PLA_DENSITY) {
            Ok(b) => b,
            Err(_) => panic!("{name}: build failed"),
        };
        assert_eq!(built.mesh.bounds().unwrap().min.z, 0.0, "{name}");
        assert!(built.validation.is_valid(), "{name}");
        assert_eq!(built.validation.merged_defects, 0, "{name}");
        for t in 0..built.mesh.triangles.len() {
            let [a, b, c] = built.mesh.triangle_points(t);
            assert!(
                (b - a).cross(c - a).length() > 1e-9,
                "{name}: triangle {t} has no area"
            );
        }
    }
}
