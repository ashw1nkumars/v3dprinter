//! Sphere tracing of the field with lighting, ambient occlusion and the build-plate grid.

use crate::camera::Camera;
use crate::image::Image;
use v3d_core::{vec3, Aabb, Sdf, Vec3};

pub const BACKGROUND: [u8; 3] = [12, 13, 14];
const PLATE: [f32; 3] = [18.0, 19.0, 21.0];
const GRID_MINOR: [f32; 3] = [30.0, 32.0, 35.0];
const GRID_MAJOR: [f32; 3] = [56.0, 60.0, 64.0];
const PART: [f32; 3] = [0.56, 0.60, 0.66];

/// Safety factor on every step: blends and modifiers give bounds, not exact distances.
const STEP_FACTOR: f64 = 0.9;
const MAX_STEPS: usize = 300;

pub struct Scene<'a> {
    sdf: &'a Sdf,
    bbox: Aabb,
    diag: f64,
    plate_center: (f64, f64),
    plate_half: f64,
}

#[derive(Clone, Copy)]
struct Sample {
    rgb: [f32; 3],
    on_part: bool,
}

impl<'a> Scene<'a> {
    pub fn new(sdf: &'a Sdf, bbox: Aabb) -> Scene<'a> {
        let size = bbox.size();
        let c = bbox.center();
        Scene {
            sdf,
            bbox,
            diag: size.length().max(1e-6),
            plate_center: (c.x, c.y),
            plate_half: size.x.max(size.y) * 0.75 + 2.0,
        }
    }

    /// Render one square panel. Edge pixels are supersampled.
    pub fn render(&self, cam: &Camera, panel: u32) -> Image {
        let n = panel as usize;
        let centre = parallel_rows(n, |y| {
            (0..n)
                .map(|x| self.sample(cam, x as f64 + 0.5, y as f64 + 0.5))
                .collect()
        });
        let at = |x: i64, y: i64| {
            centre[y.clamp(0, n as i64 - 1) as usize][x.clamp(0, n as i64 - 1) as usize].on_part
        };
        let rows = parallel_rows(n, |y| {
            (0..n)
                .map(|x| {
                    let (xi, yi) = (x as i64, y as i64);
                    let c = centre[y][x];
                    let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(dx, dy)| at(xi + dx, yi + dy) != c.on_part);
                    if !edge {
                        return c;
                    }
                    let mut acc = [0.0f32; 3];
                    for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                        let s = self.sample(cam, x as f64 + ox, y as f64 + oy);
                        for (a, v) in acc.iter_mut().zip(s.rgb) {
                            *a += v / 4.0;
                        }
                    }
                    Sample {
                        rgb: acc,
                        on_part: c.on_part,
                    }
                })
                .collect()
        });
        let mut img = Image::new(panel, panel, BACKGROUND);
        for (y, row) in rows.iter().enumerate() {
            for (x, s) in row.iter().enumerate() {
                img.set(x as u32, y as u32, to_u8(s.rgb));
            }
        }
        img
    }

    fn sample(&self, cam: &Camera, x: f64, y: f64) -> Sample {
        let (origin, dir) = cam.ray(x, y);
        let pixel_mm = 1.0 / cam.scale;
        let plane_t = (dir.z < -1e-9).then(|| -origin.z / dir.z);
        let part = self.trace(origin, dir, pixel_mm);
        match (part, plane_t) {
            (Some(t), pt) if pt.is_none_or(|p| t <= p) => Sample {
                rgb: self.shade(origin + dir * t, pixel_mm),
                on_part: true,
            },
            (_, Some(t)) => Sample {
                rgb: self.plate(origin + dir * t, pixel_mm, cam.scale),
                on_part: false,
            },
            _ => Sample {
                rgb: [
                    BACKGROUND[0] as f32,
                    BACKGROUND[1] as f32,
                    BACKGROUND[2] as f32,
                ],
                on_part: false,
            },
        }
    }

    fn trace(&self, o: Vec3, d: Vec3, pixel_mm: f64) -> Option<f64> {
        let pad = Vec3::splat(pixel_mm * 2.0 + self.diag * 0.01);
        let b = Aabb::new(self.bbox.min - pad, self.bbox.max + pad);
        let (mut t, t_exit) = slab(&b, o, d)?;
        let eps = pixel_mm * 0.2;
        for _ in 0..MAX_STEPS {
            let dist = self.sdf.eval(o + d * t);
            if dist < eps {
                return Some(t);
            }
            t += (dist * STEP_FACTOR).max(eps * 0.5);
            if t > t_exit {
                return None;
            }
        }
        None
    }

    fn shade(&self, p: Vec3, pixel_mm: f64) -> [f32; 3] {
        let n = self.sdf.gradient(p, pixel_mm * 0.5).normalized();
        let key = vec3(-0.5, -0.6, 0.8).normalized();
        let fill = vec3(0.8, 0.3, 0.25).normalized();
        let diffuse = 0.62 * n.dot(key).max(0.0) + 0.22 * n.dot(fill).max(0.0);
        let ao = self.occlusion(p, n);
        let light = (0.16 + diffuse) * (0.35 + 0.65 * ao);
        let l = light as f32;
        [PART[0] * l, PART[1] * l, PART[2] * l].map(|c| 255.0 * c.clamp(0.0, 1.0).powf(1.0 / 2.2))
    }

    /// Ambient occlusion from the field: how much closer the surface is than the sample distance.
    fn occlusion(&self, p: Vec3, n: Vec3) -> f64 {
        let step = self.diag * 0.02;
        let (mut occ, mut weight) = (0.0, 1.0);
        for i in 1..=5 {
            let h = step * i as f64;
            occ += (h - self.sdf.eval(p + n * h)).max(0.0) * weight;
            weight *= 0.6;
        }
        (1.0 - occ / (step * 2.0)).clamp(0.0, 1.0)
    }

    fn plate(&self, p: Vec3, pixel_mm: f64, scale: f64) -> [f32; 3] {
        let (dx, dy) = (p.x - self.plate_center.0, p.y - self.plate_center.1);
        if dx.abs() > self.plate_half || dy.abs() > self.plate_half {
            return [
                BACKGROUND[0] as f32,
                BACKGROUND[1] as f32,
                BACKGROUND[2] as f32,
            ];
        }
        let minor = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0]
            .into_iter()
            .find(|m| m * scale >= 6.0)
            .unwrap_or(1000.0);
        let major = minor * 5.0;
        let near = |v: f64, step: f64| {
            let f = (v / step).rem_euclid(1.0);
            f.min(1.0 - f) * step < pixel_mm * 0.6
        };
        let line = |step: f64| near(p.x, step) || near(p.y, step);
        if line(major) {
            GRID_MAJOR
        } else if line(minor) {
            GRID_MINOR
        } else {
            PLATE
        }
    }
}

fn to_u8(rgb: [f32; 3]) -> [u8; 3] {
    rgb.map(|c| c.round().clamp(0.0, 255.0) as u8)
}

/// Entry and exit distance of a ray through a box.
fn slab(b: &Aabb, o: Vec3, d: Vec3) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0f64, f64::MAX);
    for axis in 0..3 {
        let (oa, da) = (o.get(axis), d.get(axis));
        let (lo, hi) = (b.min.get(axis), b.max.get(axis));
        if da.abs() < 1e-12 {
            if oa < lo || oa > hi {
                return None;
            }
        } else {
            let (a, c) = ((lo - oa) / da, (hi - oa) / da);
            t0 = t0.max(a.min(c));
            t1 = t1.min(a.max(c));
        }
    }
    (t0 <= t1).then_some((t0, t1))
}

/// Run `row(y)` for every row on all cores and collect the results in order.
fn parallel_rows<T: Send>(n: usize, row: impl Fn(usize) -> Vec<T> + Sync) -> Vec<Vec<T>> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |t| t.get())
        .min(n.max(1));
    let mut out: Vec<Vec<T>> = (0..n).map(|_| Vec::new()).collect();
    std::thread::scope(|s| {
        let chunk = n.div_ceil(threads);
        for (ci, rows) in out.chunks_mut(chunk).enumerate() {
            let row = &row;
            s.spawn(move || {
                for (k, slot) in rows.iter_mut().enumerate() {
                    *slot = row(ci * chunk + k);
                }
            });
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slab_hits_and_misses() {
        let b = Aabb::new(vec3(-1.0, -1.0, -1.0), vec3(1.0, 1.0, 1.0));
        let (t0, t1) = slab(&b, vec3(-5.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0)).unwrap();
        assert!((t0 - 4.0).abs() < 1e-12 && (t1 - 6.0).abs() < 1e-12);
        assert!(slab(&b, vec3(-5.0, 3.0, 0.0), vec3(1.0, 0.0, 0.0)).is_none());
    }

    #[test]
    fn parallel_rows_keep_their_order() {
        let rows = parallel_rows(37, |y| vec![y, y * 2]);
        assert!(rows.iter().enumerate().all(|(y, r)| r == &vec![y, y * 2]));
    }
}
