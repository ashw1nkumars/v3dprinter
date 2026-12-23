//! Exact signed distances of the 3D primitives, all centred on the origin with the axis along Z.

use crate::math::Vec3;

pub fn sphere(p: Vec3, r: f64) -> f64 {
    p.length() - r
}

/// Box with half sizes `half` whose edges and corners are rounded by `r`.
pub fn rounded_box(p: Vec3, half: Vec3, r: f64) -> f64 {
    let q = p.abs() - (half - Vec3::splat(r));
    q.max(Vec3::ZERO).length() + q.max_elem().min(0.0) - r
}

pub fn cylinder(p: Vec3, r: f64, half_h: f64) -> f64 {
    let (dx, dz) = (p.x.hypot(p.y) - r, p.z.abs() - half_h);
    dx.max(dz).min(0.0) + dx.max(0.0).hypot(dz.max(0.0))
}

/// Frustum with radius `r1` at z = -half_h and `r2` at z = +half_h.
pub fn cone(p: Vec3, r1: f64, r2: f64, half_h: f64) -> f64 {
    let (qx, qy) = (p.x.hypot(p.y), p.z);
    let k1 = (r2, half_h);
    let k2 = (r2 - r1, 2.0 * half_h);
    let rr = if qy < 0.0 { r1 } else { r2 };
    let ca = (qx - qx.min(rr), qy.abs() - half_h);
    let k2dot = k2.0 * k2.0 + k2.1 * k2.1;
    let t = (((k1.0 - qx) * k2.0 + (k1.1 - qy) * k2.1) / k2dot.max(1e-300)).clamp(0.0, 1.0);
    let cb = (qx - k1.0 + k2.0 * t, qy - k1.1 + k2.1 * t);
    let s = if cb.0 < 0.0 && ca.1 < 0.0 { -1.0 } else { 1.0 };
    s * (ca.0 * ca.0 + ca.1 * ca.1)
        .min(cb.0 * cb.0 + cb.1 * cb.1)
        .sqrt()
}

pub fn torus(p: Vec3, major: f64, minor: f64) -> f64 {
    (p.x.hypot(p.y) - major).hypot(p.z) - minor
}

/// Capsule along Z: a segment of half length `half_len` swept by a ball of radius `r`.
pub fn capsule(p: Vec3, r: f64, half_len: f64) -> f64 {
    let z = p.z - p.z.clamp(-half_len, half_len);
    p.x.hypot(p.y).hypot(z) - r
}

/// Extrusion of a 2D distance `d2` between z = -half_h and z = +half_h.
pub fn extrude(d2: f64, z: f64, half_h: f64) -> f64 {
    let dz = z.abs() - half_h;
    d2.max(dz).min(0.0) + d2.max(0.0).hypot(dz.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec3;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn sphere_distance() {
        assert!(near(sphere(vec3(3.0, 4.0, 0.0), 2.0), 3.0));
        assert!(near(sphere(Vec3::ZERO, 2.0), -2.0));
    }

    #[test]
    fn box_distance_face_edge_corner_inside() {
        let h = vec3(2.0, 3.0, 4.0);
        assert!(near(rounded_box(vec3(5.0, 0.0, 0.0), h, 0.0), 3.0));
        assert!(near(
            rounded_box(vec3(3.0, 4.0, 0.0), h, 0.0),
            2.0_f64.sqrt()
        ));
        assert!(near(
            rounded_box(vec3(3.0, 4.0, 6.0), h, 0.0),
            6.0_f64.sqrt()
        ));
        assert!(near(rounded_box(Vec3::ZERO, h, 0.0), -2.0));
    }

    #[test]
    fn rounded_box_corner_is_pulled_in() {
        let h = Vec3::splat(2.0);
        // corner of the sharp box lies at distance sqrt(3)*r*... inside the rounding
        let c = rounded_box(vec3(2.0, 2.0, 2.0), h, 1.0);
        assert!(near(c, 3.0_f64.sqrt() - 1.0));
        assert!(near(rounded_box(vec3(2.0, 0.0, 0.0), h, 1.0), 0.0));
    }

    #[test]
    fn cylinder_distance() {
        assert!(near(cylinder(vec3(5.0, 0.0, 0.0), 2.0, 3.0), 3.0));
        assert!(near(cylinder(vec3(0.0, 0.0, 5.0), 2.0, 3.0), 2.0));
        assert!(near(cylinder(vec3(5.0, 0.0, 7.0), 2.0, 3.0), 5.0));
        assert!(near(cylinder(Vec3::ZERO, 2.0, 3.0), -2.0));
    }

    #[test]
    fn cone_degenerates_to_cylinder_and_has_slope() {
        for p in [
            vec3(3.0, 1.0, 0.5),
            vec3(0.2, 0.1, -0.4),
            vec3(1.0, 1.0, 4.0),
        ] {
            assert!(near(cone(p, 2.0, 2.0, 1.5), cylinder(p, 2.0, 1.5)));
        }
        // axis above the apex plane, and the slanted side of a 45 degree cone
        assert!(near(cone(vec3(0.0, 0.0, 3.0), 2.0, 1.0, 1.0), 2.0));
        // side of the cone from r=2 (bottom) to a point (top) is the line x + z = 1
        let side = cone(vec3(2.0, 0.0, 0.5), 2.0, 0.0, 1.0);
        assert!(near(side, 1.5 / 2.0_f64.sqrt()));
        assert!(near(cone(vec3(1.0, 0.0, 0.0), 2.0, 0.0, 1.0), 0.0));
    }

    #[test]
    fn torus_distance() {
        assert!(near(torus(vec3(5.0, 0.0, 0.0), 3.0, 1.0), 1.0));
        assert!(near(torus(vec3(3.0, 0.0, 0.0), 3.0, 1.0), -1.0));
        assert!(near(torus(Vec3::ZERO, 3.0, 1.0), 2.0));
    }

    #[test]
    fn capsule_distance() {
        assert!(near(capsule(vec3(0.0, 0.0, 6.0), 1.0, 2.0), 3.0));
        assert!(near(capsule(vec3(3.0, 0.0, 1.0), 1.0, 2.0), 2.0));
        assert!(near(capsule(Vec3::ZERO, 1.0, 2.0), -1.0));
    }

    #[test]
    fn extrude_combines_profile_and_height() {
        assert!(near(extrude(-1.0, 0.0, 2.0), -1.0));
        assert!(near(extrude(3.0, 5.0, 2.0), 3.0_f64.hypot(3.0)));
        assert!(near(extrude(-1.0, 3.0, 2.0), 1.0));
    }
}
