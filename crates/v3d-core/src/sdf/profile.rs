//! 2D profiles that `extrude` and `revolve` turn into solids.

use crate::math::{vec3, Aabb};

/// A closed 2D shape with an exact signed distance (negative inside).
#[derive(Clone, Debug, PartialEq)]
pub enum Profile {
    Rect { half: [f64; 2] },
    RoundedRect { half: [f64; 2], r: f64 },
    Circle { r: f64 },
    Polygon { pts: Vec<[f64; 2]> },
}

impl Profile {
    pub fn rect(w: f64, h: f64) -> Profile {
        Profile::Rect {
            half: [w.abs() * 0.5, h.abs() * 0.5],
        }
    }

    pub fn rounded_rect(w: f64, h: f64, r: f64) -> Profile {
        let half = [w.abs() * 0.5, h.abs() * 0.5];
        let r = r.max(0.0).min(half[0]).min(half[1]);
        Profile::RoundedRect { half, r }
    }

    pub fn circle(r: f64) -> Profile {
        Profile::Circle { r: r.abs() }
    }

    /// Needs at least three points and a non-zero area.
    pub fn polygon(pts: Vec<[f64; 2]>) -> Result<Profile, &'static str> {
        if pts.len() < 3 {
            return Err("a polygon needs at least 3 points");
        }
        let area2: f64 = (0..pts.len())
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum();
        if area2.abs() < 1e-12 {
            return Err("the polygon points enclose no area");
        }
        Ok(Profile::Polygon { pts })
    }

    pub fn dist(&self, x: f64, y: f64) -> f64 {
        match self {
            Profile::Rect { half } => rect_dist(x, y, half[0], half[1]),
            Profile::RoundedRect { half, r } => rect_dist(x, y, half[0] - r, half[1] - r) - r,
            Profile::Circle { r } => x.hypot(y) - r,
            Profile::Polygon { pts } => polygon_dist(pts, x, y),
        }
    }

    /// (min x, min y, max x, max y)
    pub fn bounds(&self) -> [f64; 4] {
        match self {
            Profile::Rect { half } | Profile::RoundedRect { half, .. } => {
                [-half[0], -half[1], half[0], half[1]]
            }
            Profile::Circle { r } => [-r, -r, *r, *r],
            Profile::Polygon { pts } => {
                pts.iter()
                    .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
                        [
                            b[0].min(p[0]),
                            b[1].min(p[1]),
                            b[2].max(p[0]),
                            b[3].max(p[1]),
                        ]
                    })
            }
        }
    }

    pub fn aabb(&self, z0: f64, z1: f64) -> Aabb {
        let b = self.bounds();
        Aabb::new(vec3(b[0], b[1], z0), vec3(b[2], b[3], z1))
    }
}

fn rect_dist(x: f64, y: f64, hx: f64, hy: f64) -> f64 {
    let (qx, qy) = (x.abs() - hx, y.abs() - hy);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)
}

fn polygon_dist(v: &[[f64; 2]], px: f64, py: f64) -> f64 {
    let n = v.len();
    let mut d = (px - v[0][0]).powi(2) + (py - v[0][1]).powi(2);
    let mut s = 1.0;
    let mut j = n - 1;
    for i in 0..n {
        let e = [v[j][0] - v[i][0], v[j][1] - v[i][1]];
        let w = [px - v[i][0], py - v[i][1]];
        let t =
            ((w[0] * e[0] + w[1] * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-300)).clamp(0.0, 1.0);
        let b = [w[0] - e[0] * t, w[1] - e[1] * t];
        d = d.min(b[0] * b[0] + b[1] * b[1]);
        let c = [py >= v[i][1], py < v[j][1], e[0] * w[1] > e[1] * w[0]];
        if c.iter().all(|&x| x) || c.iter().all(|&x| !x) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_distances() {
        let r = Profile::rect(4.0, 2.0);
        assert_eq!(r.dist(0.0, 0.0), -1.0);
        assert_eq!(r.dist(3.0, 0.0), 1.0);
        assert!((r.dist(3.0, 2.0) - 2.0_f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn rounded_rect_corner_is_cut() {
        let r = Profile::rounded_rect(4.0, 4.0, 1.0);
        let sharp = Profile::rect(4.0, 4.0);
        assert!(r.dist(1.9, 1.9) > 0.0 && sharp.dist(1.9, 1.9) < 0.0);
        assert!((r.dist(2.0, 0.0)).abs() < 1e-12);
    }

    #[test]
    fn polygon_triangle() {
        let t = Profile::polygon(vec![[0.0, 0.0], [4.0, 0.0], [0.0, 3.0]]).unwrap();
        assert!((t.dist(1.0, 1.0) + 1.0).abs() < 1e-12);
        assert!((t.dist(2.0, -2.0) - 2.0).abs() < 1e-12);
        assert!((t.dist(4.0, 3.0) - 2.4).abs() < 1e-12);
        // winding direction does not change the sign
        let cw = Profile::polygon(vec![[0.0, 3.0], [4.0, 0.0], [0.0, 0.0]]).unwrap();
        assert!((cw.dist(1.0, 1.0) + 1.0).abs() < 1e-12);
    }

    #[test]
    fn polygon_rejects_degenerate_input() {
        assert!(Profile::polygon(vec![[0.0, 0.0], [1.0, 1.0]]).is_err());
        assert!(Profile::polygon(vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]).is_err());
    }
}
