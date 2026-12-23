use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const fn vec3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    pub const ZERO: Vec3 = vec3(0.0, 0.0, 0.0);

    pub fn splat(v: f64) -> Vec3 {
        vec3(v, v, v)
    }
    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        vec3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l > 0.0 {
            self / l
        } else {
            Vec3::ZERO
        }
    }
    pub fn abs(self) -> Vec3 {
        vec3(self.x.abs(), self.y.abs(), self.z.abs())
    }
    pub fn min(self, o: Vec3) -> Vec3 {
        vec3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: Vec3) -> Vec3 {
        vec3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn max_elem(self) -> f64 {
        self.x.max(self.y).max(self.z)
    }
    pub fn get(self, axis: usize) -> f64 {
        [self.x, self.y, self.z][axis]
    }
    pub fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        vec3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        vec3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f64) -> Vec3 {
        vec3(self.x * s, self.y * s, self.z * s)
    }
}
impl Div<f64> for Vec3 {
    type Output = Vec3;
    fn div(self, s: f64) -> Vec3 {
        vec3(self.x / s, self.y / s, self.z / s)
    }
}
impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        vec3(-self.x, -self.y, -self.z)
    }
}

/// Row-major 3x3 matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3(pub [[f64; 3]; 3]);

impl Mat3 {
    pub const IDENTITY: Mat3 = Mat3([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    /// Rotation about X, then Y, then Z (angles in degrees).
    pub fn from_euler_deg(rx: f64, ry: f64, rz: f64) -> Mat3 {
        let (sx, cx) = rx.to_radians().sin_cos();
        let (sy, cy) = ry.to_radians().sin_cos();
        let (sz, cz) = rz.to_radians().sin_cos();
        let mx = Mat3([[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]]);
        let my = Mat3([[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]]);
        let mz = Mat3([[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]]);
        mz * my * mx
    }

    pub fn apply(self, v: Vec3) -> Vec3 {
        let m = &self.0;
        vec3(
            m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
            m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
            m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
        )
    }

    pub fn transpose(self) -> Mat3 {
        let m = &self.0;
        Mat3([
            [m[0][0], m[1][0], m[2][0]],
            [m[0][1], m[1][1], m[2][1]],
            [m[0][2], m[1][2], m[2][2]],
        ])
    }
}

impl Mul for Mat3 {
    type Output = Mat3;
    fn mul(self, o: Mat3) -> Mat3 {
        let mut r = [[0.0; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| self.0[i][k] * o.0[k][j]).sum();
            }
        }
        Mat3(r)
    }
}

/// Axis-aligned bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn new(min: Vec3, max: Vec3) -> Aabb {
        Aabb { min, max }
    }
    pub fn from_center_half(c: Vec3, h: Vec3) -> Aabb {
        Aabb::new(c - h, c + h)
    }
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }
    pub fn half_size(&self) -> Vec3 {
        (self.max - self.min) * 0.5
    }
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }
    pub fn union(&self, o: &Aabb) -> Aabb {
        Aabb::new(self.min.min(o.min), self.max.max(o.max))
    }
    pub fn expanded(&self, d: f64) -> Aabb {
        Aabb::new(self.min - Vec3::splat(d), self.max + Vec3::splat(d))
    }
    pub fn translated(&self, d: Vec3) -> Aabb {
        Aabb::new(self.min + d, self.max + d)
    }
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
    pub fn intersection(&self, o: &Aabb) -> Option<Aabb> {
        let min = self.min.max(o.min);
        let max = self.max.min(o.max);
        (min.x <= max.x && min.y <= max.y && min.z <= max.z).then(|| Aabb::new(min, max))
    }
    /// Euclidean distance from a point to the box (zero inside).
    pub fn distance_to_point(&self, p: Vec3) -> f64 {
        let d = (self.min - p).max(p - self.max).max(Vec3::ZERO);
        d.length()
    }
    /// Euclidean distance between two boxes (zero when they touch or overlap).
    pub fn distance_to_aabb(&self, o: &Aabb) -> f64 {
        let d = (self.min - o.max).max(o.min - self.max).max(Vec3::ZERO);
        d.length()
    }
    pub fn corners(&self) -> [Vec3; 8] {
        let (a, b) = (self.min, self.max);
        [
            vec3(a.x, a.y, a.z),
            vec3(b.x, a.y, a.z),
            vec3(a.x, b.y, a.z),
            vec3(b.x, b.y, a.z),
            vec3(a.x, a.y, b.z),
            vec3(b.x, a.y, b.z),
            vec3(a.x, b.y, b.z),
            vec3(b.x, b.y, b.z),
        ]
    }
    /// Smallest axis-aligned box holding this box after applying `m`.
    pub fn transformed(&self, m: Mat3) -> Aabb {
        let c = m.apply(self.center());
        let h = self.half_size();
        let r = &m.0;
        let ext = |i: usize| r[i][0].abs() * h.x + r[i][1].abs() * h.y + r[i][2].abs() * h.z;
        Aabb::from_center_half(c, vec3(ext(0), ext(1), ext(2)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-12
    }

    #[test]
    fn dot_cross_length() {
        let a = vec3(1.0, 2.0, 3.0);
        let b = vec3(-2.0, 0.5, 4.0);
        assert_eq!(a.dot(b), -2.0 + 1.0 + 12.0);
        let c = a.cross(b);
        assert!(c.dot(a).abs() < 1e-12 && c.dot(b).abs() < 1e-12);
        assert!((vec3(3.0, 4.0, 0.0).length() - 5.0).abs() < 1e-12);
        assert!((a.normalized().length() - 1.0).abs() < 1e-12);
        assert_eq!(Vec3::ZERO.normalized(), Vec3::ZERO);
    }

    #[test]
    fn rotation_matches_known_axes() {
        let rz = Mat3::from_euler_deg(0.0, 0.0, 90.0);
        assert!(close(rz.apply(vec3(1.0, 0.0, 0.0)), vec3(0.0, 1.0, 0.0)));
        let rx = Mat3::from_euler_deg(90.0, 0.0, 0.0);
        assert!(close(rx.apply(vec3(0.0, 1.0, 0.0)), vec3(0.0, 0.0, 1.0)));
        let ry = Mat3::from_euler_deg(0.0, 90.0, 0.0);
        assert!(close(ry.apply(vec3(0.0, 0.0, 1.0)), vec3(1.0, 0.0, 0.0)));
    }

    #[test]
    fn rotation_is_orthonormal() {
        let m = Mat3::from_euler_deg(31.0, -47.0, 123.0);
        let p = m * m.transpose();
        for (i, row) in p.0.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((v - want).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn aabb_transform_contains_rotated_corners() {
        let b = Aabb::new(vec3(-1.0, -2.0, 0.0), vec3(3.0, 1.0, 5.0));
        let m = Mat3::from_euler_deg(20.0, 35.0, 70.0);
        let t = b.transformed(m).expanded(1e-9);
        for c in b.corners() {
            assert!(t.contains(m.apply(c)));
        }
    }

    #[test]
    fn aabb_distances() {
        let a = Aabb::new(Vec3::ZERO, Vec3::splat(1.0));
        assert_eq!(a.distance_to_point(vec3(0.5, 0.5, 0.5)), 0.0);
        assert!((a.distance_to_point(vec3(4.0, 5.0, 0.5)) - 5.0).abs() < 1e-12);
        let b = a.translated(vec3(4.0, 5.0, 0.0));
        assert!((a.distance_to_aabb(&b) - 5.0).abs() < 1e-12);
        assert_eq!(a.distance_to_aabb(&a.translated(Vec3::splat(0.5))), 0.0);
    }

    #[test]
    fn aabb_intersection() {
        let a = Aabb::new(Vec3::ZERO, Vec3::splat(2.0));
        let b = a.translated(Vec3::splat(1.0));
        let i = a.intersection(&b).unwrap();
        assert_eq!((i.min, i.max), (Vec3::splat(1.0), Vec3::splat(2.0)));
        assert!(a.intersection(&a.translated(Vec3::splat(5.0))).is_none());
    }

    #[test]
    fn aabb_union_and_contains() {
        let a = Aabb::new(Vec3::ZERO, Vec3::splat(1.0));
        let b = a.translated(vec3(2.0, 0.0, 0.0));
        let u = a.union(&b);
        assert!(u.contains(vec3(1.5, 0.5, 0.5)));
        assert_eq!(u.size(), vec3(3.0, 1.0, 1.0));
    }
}
