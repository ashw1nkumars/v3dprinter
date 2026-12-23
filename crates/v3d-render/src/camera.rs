use v3d_core::{vec3, Aabb, Vec3};

/// Orthographic camera framing a box in a square panel.
pub struct Camera {
    pub center: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    /// Pixels per millimetre.
    pub scale: f64,
    /// Offset of the framed box centre in camera units, so the part is centred in the panel.
    pub offset: (f64, f64),
    pub panel: u32,
    /// How far behind the box the rays start.
    pub back: f64,
}

impl Camera {
    pub fn fit(bbox: &Aabb, (forward, up): (Vec3, Vec3), panel: u32) -> Camera {
        let right = forward.cross(up).normalized();
        let up = right.cross(forward).normalized();
        let center = bbox.center();
        let (mut u0, mut u1, mut v0, mut v1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for c in bbox.corners() {
            let d = c - center;
            let (u, v) = (d.dot(right), d.dot(up));
            u0 = u0.min(u);
            u1 = u1.max(u);
            v0 = v0.min(v);
            v1 = v1.max(v);
        }
        let extent = (u1 - u0).max(v1 - v0).max(1e-6);
        Camera {
            center,
            forward,
            right,
            up,
            scale: panel as f64 * 0.54 / extent,
            offset: ((u0 + u1) / 2.0, (v0 + v1) / 2.0),
            panel,
            back: bbox.size().length() * 2.0 + 1.0,
        }
    }

    /// World ray through the pixel position (x, y), y down.
    pub fn ray(&self, x: f64, y: f64) -> (Vec3, Vec3) {
        let half = self.panel as f64 / 2.0;
        let u = (x - half) / self.scale + self.offset.0;
        let v = -(y - half) / self.scale + self.offset.1;
        let origin = self.center + self.right * u + self.up * v - self.forward * self.back;
        (origin, self.forward)
    }

    /// Pixel position of a world point.
    pub fn project(&self, p: Vec3) -> (f64, f64) {
        let half = self.panel as f64 / 2.0;
        let d = p - self.center;
        (
            half + (d.dot(self.right) - self.offset.0) * self.scale,
            half - (d.dot(self.up) - self.offset.1) * self.scale,
        )
    }

    /// Pixel rectangle (top-left, bottom-right) covered by a box.
    pub fn project_box(&self, b: &Aabb) -> ((f64, f64), (f64, f64)) {
        let mut lo = vec3(f64::MAX, f64::MAX, 0.0);
        let mut hi = vec3(f64::MIN, f64::MIN, 0.0);
        for c in b.corners() {
            let (x, y) = self.project(c);
            lo = vec3(lo.x.min(x), lo.y.min(y), 0.0);
            hi = vec3(hi.x.max(x), hi.y.max(y), 0.0);
        }
        ((lo.x, lo.y), (hi.x, hi.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_round_trips_through_rays() {
        let b = Aabb::new(vec3(-10.0, -5.0, 0.0), vec3(10.0, 5.0, 8.0));
        for basis in [
            (vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0)),
            (vec3(0.0, 0.0, -1.0), vec3(0.0, 1.0, 0.0)),
            (vec3(-1.0, 1.0, -0.9).normalized(), vec3(0.0, 0.0, 1.0)),
        ] {
            let cam = Camera::fit(&b, basis, 256);
            let p = vec3(3.0, -2.0, 4.0);
            let (px, py) = cam.project(p);
            let (o, d) = cam.ray(px, py);
            let t = (p - o).dot(d);
            assert!((o + d * t - p).length() < 1e-9);
        }
    }

    #[test]
    fn framing_keeps_the_box_inside_the_panel() {
        let b = Aabb::new(vec3(-30.0, -20.0, 0.0), vec3(30.0, 20.0, 12.0));
        let cam = Camera::fit(
            &b,
            (vec3(-1.0, 1.0, -0.9).normalized(), vec3(0.0, 0.0, 1.0)),
            512,
        );
        let (lo, hi) = cam.project_box(&b);
        assert!(lo.0 > 60.0 && lo.1 > 60.0 && hi.0 < 452.0 && hi.1 < 452.0);
    }

    #[test]
    fn right_handed_views_put_x_to_the_right_in_front() {
        let b = Aabb::new(vec3(-1.0, -1.0, -1.0), vec3(1.0, 1.0, 1.0));
        let cam = Camera::fit(&b, (vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0)), 100);
        assert!(cam.project(vec3(1.0, 0.0, 0.0)).0 > cam.project(vec3(-1.0, 0.0, 0.0)).0);
        assert!(cam.project(vec3(0.0, 0.0, 1.0)).1 < cam.project(vec3(0.0, 0.0, -1.0)).1);
    }
}
