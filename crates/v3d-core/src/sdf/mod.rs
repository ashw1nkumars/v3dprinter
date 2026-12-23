//! Signed distance field node graph. Negative values are inside the part.
//!
//! Every node is 1-Lipschitz: a bound on how fast the value can change. The mesher and the
//! renderer rely on this to skip empty space, so smooth blends and modifiers keep to it.

mod prim;
pub mod profile;

use crate::math::{vec3, Aabb, Mat3, Vec3};
pub use profile::Profile;
use std::sync::Arc;

/// Lower and upper bound of the field over a box.
pub type Interval = (f64, f64);

#[derive(Clone)]
pub struct Sdf(Arc<Inner>);

struct Inner {
    node: Node,
    bounds: Aabb,
}

enum Node {
    Sphere {
        r: f64,
    },
    Box {
        half: Vec3,
        r: f64,
    },
    Cylinder {
        r: f64,
        half_h: f64,
    },
    Cone {
        r1: f64,
        r2: f64,
        half_h: f64,
    },
    Torus {
        major: f64,
        minor: f64,
    },
    Capsule {
        r: f64,
        half_len: f64,
    },
    Extrude {
        profile: Profile,
        half_h: f64,
    },
    Revolve {
        profile: Profile,
    },
    Union {
        a: Sdf,
        b: Sdf,
        k: f64,
    },
    Difference {
        a: Sdf,
        b: Sdf,
        k: f64,
    },
    Intersection {
        a: Sdf,
        b: Sdf,
        k: f64,
    },
    Shell {
        a: Sdf,
        t: f64,
    },
    Offset {
        a: Sdf,
        d: f64,
    },
    Translate {
        a: Sdf,
        d: Vec3,
    },
    /// `inv` maps a world point into the child's frame.
    Rotate {
        a: Sdf,
        inv: Mat3,
    },
    Scale {
        a: Sdf,
        s: f64,
    },
    Mirror {
        a: Sdf,
        axis: usize,
    },
    Linear {
        a: Sdf,
        n: usize,
        step: Vec3,
    },
    Polar {
        a: Sdf,
        copies: Vec<(Mat3, Aabb)>,
    },
}

/// Polynomial smooth minimum; equals `min` when `k` is zero. Monotone in both arguments.
fn smin(a: f64, b: f64, k: f64) -> f64 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn smax(a: f64, b: f64, k: f64) -> f64 {
    -smin(-a, -b, k)
}

impl std::fmt::Debug for Sdf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sdf(bounds={:?})", self.0.bounds)
    }
}

impl Sdf {
    fn new(node: Node, bounds: Aabb) -> Sdf {
        Sdf(Arc::new(Inner { node, bounds }))
    }

    /// Conservative box that contains the whole part (every point with a negative value).
    pub fn bounds(&self) -> Aabb {
        self.0.bounds
    }

    // Primitives are centred on the origin; the language places them on the build plate.

    pub fn sphere(r: f64) -> Sdf {
        let r = r.abs();
        Sdf::new(
            Node::Sphere { r },
            Aabb::from_center_half(Vec3::ZERO, Vec3::splat(r)),
        )
    }

    /// Box with full sizes `w`, `d`, `h` and all edges rounded by `r`.
    pub fn cuboid(w: f64, d: f64, h: f64, r: f64) -> Sdf {
        let half = vec3(w.abs(), d.abs(), h.abs()) * 0.5;
        let r = r.max(0.0).min(half.x).min(half.y).min(half.z);
        Sdf::new(
            Node::Box { half, r },
            Aabb::from_center_half(Vec3::ZERO, half),
        )
    }

    pub fn cylinder(r: f64, h: f64) -> Sdf {
        let (r, half_h) = (r.abs(), h.abs() * 0.5);
        Sdf::new(
            Node::Cylinder { r, half_h },
            Aabb::from_center_half(Vec3::ZERO, vec3(r, r, half_h)),
        )
    }

    /// Frustum: radius `r1` at the bottom, `r2` at the top.
    pub fn cone(r1: f64, r2: f64, h: f64) -> Sdf {
        let (r1, r2, half_h) = (r1.abs(), r2.abs(), h.abs() * 0.5);
        let r = r1.max(r2);
        Sdf::new(
            Node::Cone { r1, r2, half_h },
            Aabb::from_center_half(Vec3::ZERO, vec3(r, r, half_h)),
        )
    }

    pub fn torus(major: f64, minor: f64) -> Sdf {
        let (major, minor) = (major.abs(), minor.abs());
        let r = major + minor;
        Sdf::new(
            Node::Torus { major, minor },
            Aabb::from_center_half(Vec3::ZERO, vec3(r, r, minor)),
        )
    }

    /// Capsule along Z with radius `r` and total height `h` (at least `2 r`).
    pub fn capsule(r: f64, h: f64) -> Sdf {
        let r = r.abs();
        let half_len = (h.abs() * 0.5 - r).max(0.0);
        Sdf::new(
            Node::Capsule { r, half_len },
            Aabb::from_center_half(Vec3::ZERO, vec3(r, r, half_len + r)),
        )
    }

    /// Profile in the XY plane pushed along Z, centred on the origin.
    pub fn extrude(profile: Profile, h: f64) -> Sdf {
        let half_h = h.abs() * 0.5;
        let bounds = profile.aabb(-half_h, half_h);
        Sdf::new(Node::Extrude { profile, half_h }, bounds)
    }

    /// Spins the profile around Z: profile x is the radius, profile y is the height.
    pub fn revolve(profile: Profile) -> Sdf {
        let b = profile.bounds();
        let r = b[2].max(0.0);
        let bounds = Aabb::new(vec3(-r, -r, b[1]), vec3(r, r, b[3]));
        Sdf::new(Node::Revolve { profile }, bounds)
    }

    // Booleans. The smooth variants blend over a distance `k` (zero means a sharp edge).

    pub fn union(&self, o: &Sdf) -> Sdf {
        self.smooth_union(o, 0.0)
    }

    pub fn smooth_union(&self, o: &Sdf, k: f64) -> Sdf {
        let k = k.max(0.0);
        let bounds = self.bounds().union(&o.bounds()).expanded(k * 0.25);
        Sdf::new(
            Node::Union {
                a: self.clone(),
                b: o.clone(),
                k,
            },
            bounds,
        )
    }

    pub fn difference(&self, o: &Sdf) -> Sdf {
        self.smooth_difference(o, 0.0)
    }

    pub fn smooth_difference(&self, o: &Sdf, k: f64) -> Sdf {
        Sdf::new(
            Node::Difference {
                a: self.clone(),
                b: o.clone(),
                k: k.max(0.0),
            },
            self.bounds(),
        )
    }

    pub fn intersection(&self, o: &Sdf) -> Sdf {
        self.smooth_intersection(o, 0.0)
    }

    pub fn smooth_intersection(&self, o: &Sdf, k: f64) -> Sdf {
        let bounds = self
            .bounds()
            .intersection(&o.bounds())
            .unwrap_or_else(|| Aabb::from_center_half(self.bounds().center(), Vec3::splat(1e-6)));
        Sdf::new(
            Node::Intersection {
                a: self.clone(),
                b: o.clone(),
                k: k.max(0.0),
            },
            bounds,
        )
    }

    // Modifiers.

    /// Hollow the part, keeping the outer surface and a wall `t` thick inside it.
    pub fn shell(&self, t: f64) -> Sdf {
        Sdf::new(
            Node::Shell {
                a: self.clone(),
                t: t.abs(),
            },
            self.bounds(),
        )
    }

    /// Grow (positive) or shrink (negative) the surface by `d`.
    pub fn offset(&self, d: f64) -> Sdf {
        Sdf::new(
            Node::Offset { a: self.clone(), d },
            self.bounds().expanded(d.max(0.0)),
        )
    }

    /// Round every convex edge and corner with radius `r`. The part grows by `r`.
    pub fn round(&self, r: f64) -> Sdf {
        self.offset(r.abs())
    }

    // Transforms.

    pub fn translate(&self, d: Vec3) -> Sdf {
        Sdf::new(
            Node::Translate { a: self.clone(), d },
            self.bounds().translated(d),
        )
    }

    /// Rotation in degrees about X, then Y, then Z.
    pub fn rotate_deg(&self, rx: f64, ry: f64, rz: f64) -> Sdf {
        let m = Mat3::from_euler_deg(rx, ry, rz);
        Sdf::new(
            Node::Rotate {
                a: self.clone(),
                inv: m.transpose(),
            },
            self.bounds().transformed(m),
        )
    }

    /// Uniform scale about the origin; the distance is compensated so the field stays exact.
    pub fn scale(&self, s: f64) -> Sdf {
        let s = s.abs().max(1e-9);
        let b = self.bounds();
        Sdf::new(
            Node::Scale { a: self.clone(), s },
            Aabb::new(b.min * s, b.max * s),
        )
    }

    /// The part together with its reflection across the plane `axis = 0` (0 = X, 1 = Y, 2 = Z).
    pub fn mirror(&self, axis: usize) -> Sdf {
        let axis = axis.min(2);
        let b = self.bounds();
        let (lo, hi) = (b.min.get(axis), b.max.get(axis));
        let mut min = b.min;
        let mut max = b.max;
        set_axis(&mut min, axis, lo.min(-hi));
        set_axis(&mut max, axis, hi.max(-lo));
        Sdf::new(
            Node::Mirror {
                a: self.clone(),
                axis,
            },
            Aabb::new(min, max),
        )
    }

    // Patterns.

    /// `n` copies spaced by `step`, the first at the original position.
    pub fn linear_array(&self, n: usize, step: Vec3) -> Sdf {
        let n = n.max(1);
        let b = self.bounds();
        let last = step * (n - 1) as f64;
        let bounds = b.union(&b.translated(last));
        Sdf::new(
            Node::Linear {
                a: self.clone(),
                n,
                step,
            },
            bounds,
        )
    }

    /// `n` copies spread evenly around the Z axis.
    pub fn polar_array(&self, n: usize) -> Sdf {
        let n = n.max(1);
        let mut bounds = self.bounds();
        let copies = (0..n)
            .map(|i| {
                let m = Mat3::from_euler_deg(0.0, 0.0, 360.0 * i as f64 / n as f64);
                let bb = self.bounds().transformed(m);
                bounds = bounds.union(&bb);
                (m.transpose(), bb)
            })
            .collect();
        Sdf::new(
            Node::Polar {
                a: self.clone(),
                copies,
            },
            bounds,
        )
    }

    pub fn eval(&self, p: Vec3) -> f64 {
        match &self.0.node {
            Node::Sphere { r } => prim::sphere(p, *r),
            Node::Box { half, r } => prim::rounded_box(p, *half, *r),
            Node::Cylinder { r, half_h } => prim::cylinder(p, *r, *half_h),
            Node::Cone { r1, r2, half_h } => prim::cone(p, *r1, *r2, *half_h),
            Node::Torus { major, minor } => prim::torus(p, *major, *minor),
            Node::Capsule { r, half_len } => prim::capsule(p, *r, *half_len),
            Node::Extrude { profile, half_h } => {
                prim::extrude(profile.dist(p.x, p.y), p.z, *half_h)
            }
            Node::Revolve { profile } => profile.dist(p.x.hypot(p.y), p.z),
            Node::Union { a, b, k } => smin(a.eval(p), b.eval(p), *k),
            Node::Difference { a, b, k } => smax(a.eval(p), -b.eval(p), *k),
            Node::Intersection { a, b, k } => smax(a.eval(p), b.eval(p), *k),
            Node::Shell { a, t } => {
                let d = a.eval(p);
                d.max(-d - t)
            }
            Node::Offset { a, d } => a.eval(p) - d,
            Node::Translate { a, d } => a.eval(p - *d),
            Node::Rotate { a, inv } => a.eval(inv.apply(p)),
            Node::Scale { a, s } => a.eval(p / *s) * s,
            Node::Mirror { a, axis } => a.eval(p).min(a.eval(reflect(p, *axis))),
            Node::Linear { a, n, step } => {
                let mut best = f64::INFINITY;
                for i in 0..*n {
                    let off = *step * i as f64;
                    if skip_copy(a.bounds().translated(off).distance_to_point(p), best) {
                        continue;
                    }
                    best = best.min(a.eval(p - off));
                }
                best
            }
            Node::Polar { a, copies } => {
                let mut best = f64::INFINITY;
                for (inv, bb) in copies {
                    if skip_copy(bb.distance_to_point(p), best) {
                        continue;
                    }
                    best = best.min(a.eval(inv.apply(p)));
                }
                best
            }
        }
    }

    /// Lower and upper bound of the field over `b`. Always contains every value in the box.
    pub fn interval(&self, b: &Aabb) -> Interval {
        match &self.0.node {
            Node::Sphere { r } => {
                let c = b.center();
                let near = b.distance_to_point(Vec3::ZERO);
                let far = (c.abs() + b.half_size()).length();
                (near - r, far - r)
            }
            Node::Box { .. }
            | Node::Cylinder { .. }
            | Node::Cone { .. }
            | Node::Torus { .. }
            | Node::Capsule { .. }
            | Node::Extrude { .. }
            | Node::Revolve { .. } => self.lipschitz_interval(b),
            Node::Union { a, b: o, k } => {
                let (x, y) = (a.interval(b), o.interval(b));
                (smin(x.0, y.0, *k), smin(x.1, y.1, *k))
            }
            Node::Difference { a, b: o, k } => {
                let (x, y) = (a.interval(b), o.interval(b));
                (smax(x.0, -y.1, *k), smax(x.1, -y.0, *k))
            }
            Node::Intersection { a, b: o, k } => {
                let (x, y) = (a.interval(b), o.interval(b));
                (smax(x.0, y.0, *k), smax(x.1, y.1, *k))
            }
            Node::Shell { a, t } => {
                let (lo, hi) = a.interval(b);
                // max(d, -d - t) is convex in d: minimum at d = -t/2, maxima at the ends
                let f = |d: f64| d.max(-d - t);
                let low = if lo <= -t * 0.5 && -t * 0.5 <= hi {
                    -t * 0.5
                } else {
                    f(lo).min(f(hi))
                };
                (low, f(lo).max(f(hi)))
            }
            Node::Offset { a, d } => {
                let (lo, hi) = a.interval(b);
                (lo - d, hi - d)
            }
            Node::Translate { a, d } => a.interval(&b.translated(-*d)),
            Node::Rotate { a, inv } => a.interval(&b.transformed(*inv)),
            Node::Scale { a, s } => {
                let (lo, hi) = a.interval(&Aabb::new(b.min / *s, b.max / *s));
                (lo * s, hi * s)
            }
            Node::Mirror { a, axis } => {
                let x = a.interval(b);
                let y = a.interval(&reflect_box(b, *axis));
                (x.0.min(y.0), x.1.min(y.1))
            }
            Node::Linear { a, n, step } => {
                let mut best = (f64::INFINITY, f64::INFINITY);
                for i in 0..*n {
                    let off = *step * i as f64;
                    if skip_copy(a.bounds().translated(off).distance_to_aabb(b), best.1) {
                        continue;
                    }
                    let v = a.interval(&b.translated(-off));
                    best = (best.0.min(v.0), best.1.min(v.1));
                }
                best
            }
            Node::Polar { a, copies } => {
                let mut best = (f64::INFINITY, f64::INFINITY);
                for (inv, bb) in copies {
                    if skip_copy(bb.distance_to_aabb(b), best.1) {
                        continue;
                    }
                    let v = a.interval(&b.transformed(*inv));
                    best = (best.0.min(v.0), best.1.min(v.1));
                }
                best
            }
        }
    }

    fn lipschitz_interval(&self, b: &Aabb) -> Interval {
        let v = self.eval(b.center());
        let r = b.half_size().length();
        (v - r, v + r)
    }

    /// Central-difference gradient with step `h`.
    pub fn gradient(&self, p: Vec3, h: f64) -> Vec3 {
        let d = |dx: f64, dy: f64, dz: f64| self.eval(p + vec3(dx, dy, dz));
        vec3(
            d(h, 0.0, 0.0) - d(-h, 0.0, 0.0),
            d(0.0, h, 0.0) - d(0.0, -h, 0.0),
            d(0.0, 0.0, h) - d(0.0, 0.0, -h),
        ) / (2.0 * h)
    }
}

/// A copy whose bounding box is `dist` away cannot lower the minimum below `best`.
/// Inside its box (`dist == 0`) nothing is known, so the copy must be evaluated.
fn skip_copy(dist: f64, best: f64) -> bool {
    dist > 0.0 && dist >= best
}

fn set_axis(v: &mut Vec3, axis: usize, value: f64) {
    match axis {
        0 => v.x = value,
        1 => v.y = value,
        _ => v.z = value,
    }
}

fn reflect(mut p: Vec3, axis: usize) -> Vec3 {
    let v = -p.get(axis);
    set_axis(&mut p, axis, v);
    p
}

fn reflect_box(b: &Aabb, axis: usize) -> Aabb {
    let (mut min, mut max) = (b.min, b.max);
    set_axis(&mut min, axis, -b.max.get(axis));
    set_axis(&mut max, axis, -b.min.get(axis));
    Aabb::new(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn union_difference_intersection_of_spheres() {
        let a = Sdf::sphere(2.0);
        let b = Sdf::sphere(2.0).translate(vec3(3.0, 0.0, 0.0));
        let p = vec3(1.5, 0.0, 0.0);
        assert!(near(a.union(&b).eval(p), -0.5));
        assert!(near(a.intersection(&b).eval(p), -0.5));
        assert!(near(a.difference(&b).eval(p), 0.5));
        assert!(near(a.union(&b).eval(vec3(0.0, 0.0, 5.0)), 5.0 - 2.0));
    }

    #[test]
    fn smooth_union_fills_the_crease_and_matches_far_away() {
        let a = Sdf::cuboid(4.0, 4.0, 4.0, 0.0);
        let b = Sdf::cuboid(4.0, 4.0, 4.0, 0.0).translate(vec3(4.0, 0.0, 0.0));
        let blend = a.smooth_union(&b, 2.0);
        // above the seam the sharp union has d = 0.0 surface; the blend dips below it
        let seam = vec3(2.0, 0.0, 2.2);
        assert!(blend.eval(seam) < a.union(&b).eval(seam));
        let far = vec3(10.0, 0.0, 0.0);
        assert!(near(blend.eval(far), a.union(&b).eval(far)));
        assert!(blend.eval(vec3(2.0, 0.0, 0.0)) <= a.union(&b).eval(vec3(2.0, 0.0, 0.0)));
    }

    #[test]
    fn smooth_difference_never_removes_less_than_it_keeps() {
        let a = Sdf::cuboid(6.0, 6.0, 6.0, 0.0);
        let b = Sdf::sphere(2.0).translate(vec3(0.0, 0.0, 3.0));
        let (sharp, soft) = (a.difference(&b), a.smooth_difference(&b, 1.0));
        for p in [
            vec3(0.0, 0.0, 2.0),
            vec3(2.5, 0.0, 3.0),
            vec3(1.0, 1.0, -1.0),
        ] {
            assert!(soft.eval(p) >= sharp.eval(p) - 1e-12);
        }
    }

    #[test]
    fn shell_keeps_outer_surface_and_wall_thickness() {
        let s = Sdf::sphere(5.0).shell(1.0);
        assert!(near(s.eval(vec3(5.0, 0.0, 0.0)), 0.0));
        assert!(near(s.eval(vec3(4.0, 0.0, 0.0)), 0.0));
        assert!(s.eval(vec3(4.5, 0.0, 0.0)) < 0.0);
        assert!(s.eval(Vec3::ZERO) > 0.0);
    }

    #[test]
    fn offset_and_round_grow_by_the_requested_distance() {
        let b = Sdf::cuboid(2.0, 2.0, 2.0, 0.0);
        assert!(near(b.offset(0.5).eval(vec3(1.5, 0.0, 0.0)), 0.0));
        assert!(near(b.offset(-0.5).eval(vec3(0.5, 0.0, 0.0)), 0.0));
        // rounded corner: the sharp corner point is no longer on the surface
        let r = b.round(1.0);
        assert!(r.eval(vec3(2.0, 2.0, 2.0)) > 0.0);
        assert!(near(r.eval(vec3(2.0, 0.0, 0.0)), 0.0));
    }

    #[test]
    fn translate_rotate_scale_mirror() {
        let s = Sdf::sphere(1.0).translate(vec3(5.0, 0.0, 0.0));
        assert!(near(s.eval(vec3(5.0, 0.0, 0.0)), -1.0));
        let r = Sdf::cuboid(10.0, 2.0, 2.0, 0.0).rotate_deg(0.0, 0.0, 90.0);
        assert!(near(r.eval(vec3(0.0, 5.0, 0.0)), 0.0));
        assert!(near(r.eval(vec3(5.0, 0.0, 0.0)), 4.0));
        let k = Sdf::sphere(1.0).scale(3.0);
        assert!(near(k.eval(vec3(5.0, 0.0, 0.0)), 2.0));
        let m = Sdf::sphere(1.0).translate(vec3(4.0, 0.0, 0.0)).mirror(0);
        assert!(near(m.eval(vec3(-4.0, 0.0, 0.0)), -1.0));
        assert!(near(m.eval(vec3(4.0, 0.0, 0.0)), -1.0));
        assert_eq!(m.bounds().min.x, -5.0);
    }

    #[test]
    fn linear_array_repeats_the_part() {
        let a = Sdf::sphere(1.0).linear_array(3, vec3(4.0, 0.0, 0.0));
        for i in 0..3 {
            assert!(near(a.eval(vec3(4.0 * i as f64, 0.0, 0.0)), -1.0));
        }
        assert!(a.eval(vec3(12.0, 0.0, 0.0)) > 0.0);
        assert_eq!(a.bounds().max.x, 9.0);
    }

    #[test]
    fn polar_array_spreads_around_z() {
        let a = Sdf::sphere(1.0)
            .translate(vec3(5.0, 0.0, 0.0))
            .polar_array(4);
        for (x, y) in [(5.0, 0.0), (0.0, 5.0), (-5.0, 0.0), (0.0, -5.0)] {
            assert!(near(a.eval(vec3(x, y, 0.0)), -1.0));
        }
        assert!(a.eval(vec3(3.5, 3.5, 0.0)) > 0.0);
    }

    #[test]
    fn extrude_and_revolve_make_solids() {
        let e = Sdf::extrude(Profile::rect(4.0, 2.0), 6.0);
        assert!(near(e.eval(vec3(0.0, 0.0, 0.0)), -1.0));
        assert!(near(e.eval(vec3(0.0, 0.0, 4.0)), 1.0));
        // a rectangle from r=2..4 spun around Z makes a ring (washer)
        let ring = Sdf::revolve(
            Profile::polygon(vec![[2.0, 0.0], [4.0, 0.0], [4.0, 1.0], [2.0, 1.0]]).unwrap(),
        );
        assert!(near(ring.eval(vec3(0.0, 3.0, 0.5)), -0.5));
        assert!(ring.eval(Vec3::ZERO) > 0.0);
        assert_eq!(ring.bounds().max.x, 4.0);
    }

    #[test]
    fn intersection_of_disjoint_bounds_is_empty() {
        let a = Sdf::sphere(1.0);
        let b = Sdf::sphere(1.0).translate(vec3(10.0, 0.0, 0.0));
        let i = a.intersection(&b);
        assert!(i.eval(Vec3::ZERO) > 0.0 && i.eval(vec3(10.0, 0.0, 0.0)) > 0.0);
    }

    #[test]
    fn sphere_interval_is_exact() {
        let s = Sdf::sphere(2.0);
        let b = Aabb::new(vec3(3.0, -1.0, -1.0), vec3(5.0, 1.0, 1.0));
        let (lo, hi) = s.interval(&b);
        assert!(near(lo, 1.0));
        assert!(near(hi, 27.0_f64.sqrt() - 2.0));
    }
}
