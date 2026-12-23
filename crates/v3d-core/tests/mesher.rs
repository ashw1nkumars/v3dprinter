mod common;

use common::{random_tree, Rng};
use std::f64::consts::PI;
use v3d_core::{mesh_sdf, vec3, MeshError, MeshOptions, Profile, Sdf, Vec3};

fn mesh(sdf: &Sdf, cell: Option<f64>) -> v3d_core::Mesh {
    mesh_sdf(
        sdf,
        &MeshOptions {
            cell_size: cell,
            ..MeshOptions::default()
        },
    )
    .expect("mesh")
}

fn assert_valid(m: &v3d_core::Mesh) -> v3d_core::Validation {
    let v = m.validate();
    assert!(v.is_valid(), "invalid mesh: {:?}", v.problems());
    v
}

#[test]
fn sphere_volume_and_topology() {
    let r = 10.0;
    let m = mesh(&Sdf::sphere(r), None);
    let v = assert_valid(&m);
    let exact = 4.0 / 3.0 * PI * r.powi(3);
    assert!(
        (v.volume - exact).abs() / exact < 0.005,
        "volume {} vs {exact}",
        v.volume
    );
    assert_eq!(v.euler, 2);
}

#[test]
fn box_volume_is_exact_and_corners_are_sharp() {
    let s = Sdf::cuboid(20.3, 10.7, 5.1, 0.0);
    let m = mesh(&s, None);
    let v = assert_valid(&m);
    let exact = 20.3 * 10.7 * 5.1;
    assert!(
        (v.volume - exact).abs() / exact < 1e-3,
        "volume {}",
        v.volume
    );
    assert_eq!(v.euler, 2);
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let corner = vec3(sx * 10.15, sy * 5.35, sz * 2.55);
                let nearest = (0..m.positions.len() as u32)
                    .map(|i| (m.vertex(i) - corner).length())
                    .fold(f64::MAX, f64::min);
                assert!(
                    nearest < 1e-3,
                    "corner {corner:?} is {nearest} from the nearest vertex"
                );
            }
        }
    }
}

#[test]
fn genus_follows_the_shape() {
    let torus = mesh(&Sdf::torus(8.0, 2.5), None);
    assert_eq!(assert_valid(&torus).euler, 0);
    let plate = Sdf::cuboid(30.0, 20.0, 4.0, 0.0);
    let holed = plate.difference(&Sdf::cylinder(3.0, 10.0));
    assert_eq!(assert_valid(&mesh(&holed, None)).euler, 0);
    let two_holes = holed.difference(&Sdf::cylinder(3.0, 10.0).translate(vec3(10.0, 0.0, 0.0)));
    assert_eq!(assert_valid(&mesh(&two_holes, None)).euler, -2);
    // a shell is a body with an inner void: two closed surfaces, Euler characteristic 4
    let hollow = Sdf::sphere(10.0).shell(2.0);
    assert_eq!(assert_valid(&mesh(&hollow, None)).euler, 4);
}

#[test]
fn separate_bodies_are_both_meshed() {
    let two = Sdf::sphere(3.0).union(&Sdf::sphere(3.0).translate(vec3(12.0, 0.0, 0.0)));
    let v = assert_valid(&mesh(&two, None));
    assert_eq!(v.euler, 4);
    let exact = 2.0 * 4.0 / 3.0 * PI * 27.0;
    assert!((v.volume - exact).abs() / exact < 0.01);
}

#[test]
fn coarser_cells_use_fewer_triangles_and_stay_valid() {
    let s = Sdf::sphere(10.0);
    let fine = mesh(&s, Some(0.3));
    let coarse = mesh(&s, Some(1.5));
    assert_valid(&fine);
    assert_valid(&coarse);
    assert!(fine.triangles.len() > coarse.triangles.len() * 10);
}

#[test]
fn finest_level_is_capped() {
    // a 20 mm rod asked for 1 nm cells is meshed at 20 / 500 = 0.04 mm instead
    let rod = Sdf::cylinder(0.5, 20.0);
    let m = mesh(&rod, Some(1e-9));
    assert_valid(&m);
    let capped = mesh(&rod, Some(20.0 / 500.0));
    assert_eq!(m.triangles.len(), capped.triangles.len());
    assert!(m.triangles.len() < 500_000);
}

#[test]
fn empty_part_is_reported() {
    let none = Sdf::sphere(2.0).intersection(&Sdf::sphere(2.0).translate(vec3(10.0, 0.0, 0.0)));
    assert_eq!(
        mesh_sdf(&none, &MeshOptions::default()).unwrap_err(),
        MeshError::Empty
    );
}

#[test]
fn smooth_blend_is_valid_and_fills_the_crease() {
    let a = Sdf::cuboid(10.0, 10.0, 10.0, 0.0);
    let b = Sdf::cuboid(10.0, 10.0, 10.0, 0.0).translate(vec3(8.0, 0.0, 6.0));
    let sharp = assert_valid(&mesh(&a.union(&b), None)).volume;
    let blend = assert_valid(&mesh(&a.smooth_union(&b, 3.0), None)).volume;
    assert!(blend > sharp);
}

#[test]
fn thin_features_a_few_cells_wide_survive() {
    let rib = Sdf::extrude(Profile::rect(30.0, 1.2), 10.0);
    let m = mesh(&rib, Some(0.3));
    let v = assert_valid(&m);
    assert!((v.volume - 30.0 * 1.2 * 10.0).abs() / 360.0 < 0.02);
}

#[test]
fn random_csg_trees_always_give_closed_two_manifolds() {
    let count: u64 = std::env::var("V3D_FUZZ_TREES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(150);
    let mut meshed = 0;
    for seed in 0..count {
        let mut rng = Rng::new(7000 + seed);
        let tree = random_tree(&mut rng, 1 + (seed % 3) as u32);
        let extent = tree.bounds().size().max_elem();
        match mesh_sdf(
            &tree,
            &MeshOptions {
                cell_size: Some(extent / 48.0),
                attempts: 1,
            },
        ) {
            Ok(m) => {
                let v = m.validate();
                assert!(v.is_valid(), "seed {seed}: {:?}", v.problems());
                meshed += 1;
            }
            Err(MeshError::Empty) => {}
        }
    }
    assert!(
        meshed as u64 > count / 2,
        "only {meshed} of {count} trees had a volume"
    );
}

#[test]
fn rotated_and_offset_parts_stay_valid() {
    let mut rng = Rng::new(99);
    for _ in 0..8 {
        let s = Sdf::cuboid(14.0, 9.0, 6.0, 0.0)
            .difference(&Sdf::cylinder(2.0, 20.0).translate(vec3(rng.range(-3.0, 3.0), 0.0, 0.0)))
            .rotate_deg(
                rng.range(0.0, 90.0),
                rng.range(0.0, 90.0),
                rng.range(0.0, 90.0),
            )
            .translate(Vec3::splat(rng.range(-5.0, 5.0)));
        assert_valid(&mesh(&s, Some(0.5)));
    }
}

fn block(w: f64, d: f64, h: f64, x: f64, y: f64, z: f64) -> Sdf {
    Sdf::cuboid(w, d, h, 0.0).translate(vec3(x, y, z + h / 2.0))
}

struct Measured {
    surface_area_mm2: f64,
    volume_mm3: f64,
}

fn measured(m: &v3d_core::Mesh) -> Measured {
    let area = (0..m.triangles.len())
        .map(|t| {
            let [a, b, c] = m.triangle_points(t);
            (b - a).cross(c - a).length() / 2.0
        })
        .sum();
    Measured {
        surface_area_mm2: area,
        volume_mm3: m.signed_volume(),
    }
}

fn stats_of(s: &Sdf) -> (v3d_core::Validation, Measured) {
    let m = mesh(s, None);
    (assert_valid(&m), measured(&m))
}

#[test]
fn boxes_sharing_a_face_fuse_into_one_shell() {
    let s = block(20.0, 20.0, 10.0, 0.0, 0.0, 0.0).union(&block(20.0, 20.0, 10.0, 20.0, 0.0, 0.0));
    let (v, st) = stats_of(&s);
    assert_eq!((v.shells, v.merged_defects, v.euler), (1, 0, 2));
    assert!(
        (st.surface_area_mm2 - 2800.0).abs() / 2800.0 < 0.01,
        "area {}",
        st.surface_area_mm2
    );
    assert!((st.volume_mm3 - 8000.0).abs() < 8.0);
}

#[test]
fn flush_cuts_leave_no_zero_thickness_skin() {
    let s =
        block(20.0, 20.0, 10.0, 0.0, 0.0, 0.0).difference(&block(10.0, 20.0, 10.0, 5.0, 0.0, 0.0));
    let (v, st) = stats_of(&s);
    assert_eq!((v.shells, v.merged_defects), (1, 0));
    assert!(
        (st.volume_mm3 - 2000.0).abs() < 4.0,
        "volume {}",
        st.volume_mm3
    );
    assert!(
        (st.surface_area_mm2 - 1000.0).abs() / 1000.0 < 0.01,
        "area {}",
        st.surface_area_mm2
    );
}

#[test]
fn boxes_touching_along_an_edge_are_valid_or_reported() {
    let a = block(20.0, 20.0, 10.0, 0.0, 0.0, 0.0);
    let b = block(20.0, 20.0, 10.0, 20.0, 0.0, 0.0);
    let top = block(10.0, 10.0, 10.0, 15.0, 15.0, 10.0);
    let s = a.union(&b).union(&top);
    let m = mesh(&s, None);
    let v = m.validate();
    // either the contact is represented cleanly (every defect-free shell) or it is reported
    assert!(v.is_valid() || !v.problems().is_empty());
    assert!(v.is_valid(), "{:?}", v.problems());
    let st = measured(&m);
    assert!(
        (st.surface_area_mm2 - 3400.0).abs() / 3400.0 < 0.01,
        "area {}",
        st.surface_area_mm2
    );
    assert!((st.volume_mm3 - 9000.0).abs() < 9.0);
}

#[test]
fn hollow_parts_report_their_cavity_as_a_warning() {
    let hollow = Sdf::sphere(10.0).shell(2.0);
    let v = assert_valid(&mesh(&hollow, None));
    assert_eq!((v.shells, v.sealed_cavities), (2, 1));
    assert!(!v.warnings().is_empty());
}
