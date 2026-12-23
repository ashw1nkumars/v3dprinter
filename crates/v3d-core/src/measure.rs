//! Measurements: mesh statistics, planar cross-sections and ray probes.

use crate::math::{vec3, Aabb, Vec3};
use crate::mesh::Mesh;
use crate::sdf::Sdf;
use std::collections::HashMap;

/// PLA density in g/cm3.
pub const PLA_DENSITY: f64 = 1.24;

#[derive(Clone, Debug, PartialEq)]
pub struct MeshStats {
    pub bbox: Aabb,
    pub volume_mm3: f64,
    pub surface_area_mm2: f64,
    pub centroid: Vec3,
    pub vertices: usize,
    pub triangles: usize,
    pub mass_g: f64,
}

/// Statistics of a mesh. The volume comes from the divergence theorem, so it is only
/// meaningful for a closed mesh; `density` is in g/cm3.
pub fn mesh_stats(mesh: &Mesh, density: f64) -> Option<MeshStats> {
    let bbox = mesh.bounds()?;
    let (mut volume, mut area, mut moment) = (0.0, 0.0, Vec3::ZERO);
    for t in 0..mesh.triangles.len() {
        let [a, b, c] = mesh.triangle_points(t);
        let det = a.dot(b.cross(c));
        volume += det / 6.0;
        area += (b - a).cross(c - a).length() * 0.5;
        moment = moment + (a + b + c) * (det / 24.0);
    }
    let centroid = if volume.abs() > 1e-12 {
        moment / volume
    } else {
        bbox.center()
    };
    Some(MeshStats {
        bbox,
        volume_mm3: volume,
        surface_area_mm2: area,
        centroid,
        vertices: mesh.positions.len(),
        triangles: mesh.triangles.len(),
        mass_g: volume / 1000.0 * density,
    })
}

/// Outlines of the part at one height. Outer loops run counter-clockwise and holes clockwise,
/// so the signed areas add up to the section area.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub z: f64,
    pub loops: Vec<Vec<[f64; 2]>>,
    pub area: f64,
}

/// Cut the part with the plane at height `z` using marching squares on the field.
/// `cell` is the sample spacing in mm (default: longest bounding-box side over 160).
pub fn cross_section(sdf: &Sdf, z: f64, cell: Option<f64>) -> Section {
    let b = sdf.bounds();
    let mut section = Section {
        z,
        ..Section::default()
    };
    if z < b.min.z || z > b.max.z {
        return section;
    }
    let extent = b.size().x.max(b.size().y);
    let h = cell
        .filter(|c| *c > 0.0)
        .unwrap_or(extent / 160.0)
        .max(extent / 1000.0);
    let (ox, oy) = (b.min.x - 2.0 * h, b.min.y - 2.0 * h);
    let nx = ((b.size().x / h).ceil() as usize) + 5;
    let ny = ((b.size().y / h).ceil() as usize) + 5;
    let at = |i: usize, j: usize| vec3(ox + i as f64 * h, oy + j as f64 * h, z);
    let field: Vec<f64> = (0..(nx + 1) * (ny + 1))
        .map(|n| sdf.eval(at(n % (nx + 1), n / (nx + 1))))
        .collect();
    let value = |i: usize, j: usize| field[j * (nx + 1) + i];

    // A crossing sits on a grid edge: (i, j, 0) is the edge towards +x, (i, j, 1) towards +y.
    type Edge = (usize, usize, u8);
    let mut next: HashMap<Edge, Edge> = HashMap::new();
    for j in 0..ny {
        for i in 0..nx {
            // corners and edges in counter-clockwise order
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let edges: [Edge; 4] = [(i, j, 0), (i + 1, j, 1), (i, j + 1, 0), (i, j, 1)];
            let inside: Vec<bool> = corners.iter().map(|&(a, c)| value(a, c) < 0.0).collect();
            // (edge index, leaving the inside when walking counter-clockwise)
            let crossings: Vec<(usize, bool)> = (0..4)
                .filter(|&k| inside[k] != inside[(k + 1) % 4])
                .map(|k| (k, inside[k]))
                .collect();
            let mut link = |from: usize, to: usize| {
                next.insert(edges[crossings[from].0], edges[crossings[to].0]);
            };
            match crossings.len() {
                2 => {
                    let leave = if crossings[0].1 { 0 } else { 1 };
                    link(leave, 1 - leave);
                }
                4 => {
                    let centre_inside = sdf.eval(at(i, j) + vec3(h, h, 0.0) * 0.5) < 0.0;
                    for (k, c) in crossings.iter().enumerate() {
                        if c.1 {
                            let partner = if centre_inside {
                                (k + 1) % 4
                            } else {
                                (k + 3) % 4
                            };
                            link(k, partner);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let point = |e: Edge| -> [f64; 2] {
        let (i, j, axis) = e;
        let (a, c) = if axis == 0 {
            (at(i, j), at(i + 1, j))
        } else {
            (at(i, j), at(i, j + 1))
        };
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        let inside_lo = sdf.eval(a) < 0.0;
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if (sdf.eval(a + (c - a) * mid) < 0.0) == inside_lo {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let p = a + (c - a) * (0.5 * (lo + hi));
        [p.x, p.y]
    };

    let mut starts: Vec<Edge> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut seen: std::collections::HashSet<Edge> = std::collections::HashSet::new();
    for start in starts {
        if seen.contains(&start) {
            continue;
        }
        let mut poly = Vec::new();
        let mut cur = start;
        loop {
            seen.insert(cur);
            poly.push(point(cur));
            match next.get(&cur) {
                Some(&n) if n != start => cur = n,
                _ => break,
            }
            if seen.contains(&cur) {
                break;
            }
        }
        if poly.len() >= 3 {
            section.area += shoelace(&poly);
            section.loops.push(poly);
        }
    }
    section
}

fn shoelace(p: &[[f64; 2]]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        * 0.5
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    /// Distance from the origin along the (normalised) direction.
    pub distance: f64,
    /// True when the ray passes from outside the part into it.
    pub entering: bool,
}

/// Every surface crossing along the ray up to `max_dist`, in order. The step follows the field
/// (it can never jump over a surface) with a floor of 0.005 mm, so a wall thinner than that
/// can be missed.
pub fn ray_hits(sdf: &Sdf, origin: Vec3, dir: Vec3, max_dist: f64) -> Vec<RayHit> {
    const FLOOR: f64 = 0.005;
    let dir = dir.normalized();
    let mut hits = Vec::new();
    if dir == Vec3::ZERO {
        return hits;
    }
    let f = |t: f64| sdf.eval(origin + dir * t);
    let (mut t, mut prev) = (0.0, f(0.0));
    let mut steps = 0;
    while t < max_dist && steps < 400_000 {
        steps += 1;
        let step = (prev.abs() * 0.9).max(FLOOR);
        let next_t = (t + step).min(max_dist);
        let cur = f(next_t);
        if (prev < 0.0) != (cur < 0.0) {
            let (mut lo, mut hi) = (t, next_t);
            for _ in 0..50 {
                let mid = 0.5 * (lo + hi);
                if (f(mid) < 0.0) == (prev < 0.0) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            hits.push(RayHit {
                distance: 0.5 * (lo + hi),
                entering: prev >= 0.0,
            });
        }
        t = next_t;
        prev = cur;
        if t >= max_dist {
            break;
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{mesh_sdf, MeshOptions};
    use std::f64::consts::PI;

    fn mesh(s: &Sdf) -> Mesh {
        mesh_sdf(s, &MeshOptions::default()).unwrap()
    }

    #[test]
    fn box_statistics_are_exact() {
        let s = Sdf::cuboid(10.0, 20.0, 30.0, 0.0).translate(vec3(5.0, 0.0, 15.0));
        let st = mesh_stats(&mesh(&s), PLA_DENSITY).unwrap();
        assert!((st.volume_mm3 - 6000.0).abs() < 6.0);
        assert!((st.surface_area_mm2 - 2.0 * (200.0 + 300.0 + 600.0)).abs() < 5.0);
        assert!((st.centroid - vec3(5.0, 0.0, 15.0)).length() < 0.05);
        assert!((st.mass_g - 6.0 * PLA_DENSITY).abs() < 0.01);
        assert!((st.bbox.size() - vec3(10.0, 20.0, 30.0)).length() < 0.01);
    }

    #[test]
    fn ten_mm_cube_of_pla_weighs_1_24_grams() {
        let st = mesh_stats(&mesh(&Sdf::cuboid(10.0, 10.0, 10.0, 0.0)), PLA_DENSITY).unwrap();
        assert!((st.mass_g - 1.24).abs() < 0.005, "{}", st.mass_g);
    }

    #[test]
    fn sphere_area_is_close() {
        let st = mesh_stats(&mesh(&Sdf::sphere(10.0)), 1.0).unwrap();
        let exact = 4.0 * PI * 100.0;
        assert!((st.surface_area_mm2 - exact).abs() / exact < 0.01);
    }

    #[test]
    fn disc_section_area_matches_the_circle() {
        let s = Sdf::sphere(10.0);
        for z in [0.0, 5.0, -8.0] {
            let sec = cross_section(&s, z, None);
            assert_eq!(sec.loops.len(), 1);
            let exact = PI * (100.0 - z * z);
            assert!(
                (sec.area - exact).abs() / exact < 0.01,
                "z={z}: {} vs {exact}",
                sec.area
            );
        }
        assert!(cross_section(&s, 11.0, None).loops.is_empty());
    }

    #[test]
    fn holes_are_clockwise_and_subtract() {
        let plate = Sdf::cuboid(30.0, 20.0, 4.0, 0.0).difference(&Sdf::cylinder(4.0, 10.0));
        let sec = cross_section(&plate, 0.0, None);
        assert_eq!(sec.loops.len(), 2);
        let exact = 600.0 - PI * 16.0;
        assert!((sec.area - exact).abs() / exact < 0.01, "{}", sec.area);
        let signs: Vec<bool> = sec.loops.iter().map(|l| shoelace(l) > 0.0).collect();
        assert!(signs.contains(&true) && signs.contains(&false));
    }

    #[test]
    fn two_bodies_give_two_loops() {
        let s = Sdf::sphere(3.0).union(&Sdf::sphere(3.0).translate(vec3(10.0, 0.0, 0.0)));
        assert_eq!(cross_section(&s, 0.0, None).loops.len(), 2);
    }

    #[test]
    fn ray_through_a_sphere_hits_twice() {
        let s = Sdf::sphere(5.0);
        let hits = ray_hits(&s, vec3(-20.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), 100.0);
        assert_eq!(hits.len(), 2);
        assert!((hits[0].distance - 15.0).abs() < 1e-6 && hits[0].entering);
        assert!((hits[1].distance - 25.0).abs() < 1e-6 && !hits[1].entering);
    }

    #[test]
    fn ray_measures_wall_thickness_and_stops_at_max_distance() {
        let wall = Sdf::cuboid(40.0, 40.0, 1.2, 0.0);
        let hits = ray_hits(&wall, vec3(0.0, 0.0, 10.0), vec3(0.0, 0.0, -1.0), 100.0);
        assert_eq!(hits.len(), 2);
        assert!((hits[1].distance - hits[0].distance - 1.2).abs() < 1e-6);
        let short = ray_hits(&wall, vec3(0.0, 0.0, 10.0), vec3(0.0, 0.0, -1.0), 9.0);
        assert!(short.is_empty());
        assert!(ray_hits(&wall, vec3(0.0, 0.0, 10.0), Vec3::ZERO, 9.0).is_empty());
    }
}
