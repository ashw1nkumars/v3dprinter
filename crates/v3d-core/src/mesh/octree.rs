//! Octree walk that finds the grid cells a surface can cross, skipping empty space.

use crate::math::{vec3, Aabb, Vec3};
use crate::sdf::Sdf;

/// A regular grid of cubic cells. `root` is the power-of-two cell count of the octree root.
pub struct Grid {
    pub origin: Vec3,
    pub h: f64,
    pub dims: [u32; 3],
    pub root: u32,
}

impl Grid {
    /// Grid of cell size `h` around `bounds`, padded by whole empty cells and shifted by
    /// `shift` (a fraction of a cell per axis, in `0..1`).
    pub fn new(bounds: &Aabb, h: f64, shift: Vec3) -> Grid {
        let origin = bounds.min - (shift + Vec3::splat(2.0)) * h;
        let size = bounds.size();
        let n = |s: f64| (s / h).ceil() as u32 + 6;
        let dims = [n(size.x), n(size.y), n(size.z)];
        let root = dims.iter().max().copied().unwrap_or(1).next_power_of_two();
        Grid {
            origin,
            h,
            dims,
            root,
        }
    }

    pub fn corner(&self, i: u32, j: u32, k: u32) -> Vec3 {
        self.origin + vec3(i as f64, j as f64, k as f64) * self.h
    }

    fn cell_box(&self, at: [u32; 3], size: u32) -> Aabb {
        let min = self.corner(at[0], at[1], at[2]);
        Aabb::new(min, min + Vec3::splat(size as f64 * self.h))
    }
}

#[derive(Clone, Copy)]
struct Node {
    at: [u32; 3],
    size: u32,
}

impl Node {
    fn children(self) -> impl Iterator<Item = Node> {
        let half = self.size / 2;
        (0..8u32).map(move |c| Node {
            at: [
                self.at[0] + (c & 1) * half,
                self.at[1] + (c >> 1 & 1) * half,
                self.at[2] + (c >> 2 & 1) * half,
            ],
            size: half,
        })
    }
}

/// Indices of the unit cells whose interval bound cannot rule out a surface crossing.
pub fn leaf_cells(sdf: &Sdf, grid: &Grid) -> Vec<[u32; 3]> {
    let root = Node {
        at: [0, 0, 0],
        size: grid.root,
    };
    let mut frontier = vec![root];
    for _ in 0..2 {
        frontier = frontier
            .into_iter()
            .flat_map(|n| {
                if n.size == 1 {
                    vec![n]
                } else {
                    n.children().collect()
                }
            })
            .collect();
    }
    let parts = crate::par::map(&frontier, |&n| {
        let mut out = Vec::new();
        visit(sdf, grid, n, &mut out);
        out
    });
    parts.into_iter().flatten().collect()
}

fn visit(sdf: &Sdf, grid: &Grid, n: Node, out: &mut Vec<[u32; 3]>) {
    if n.at[0] >= grid.dims[0] || n.at[1] >= grid.dims[1] || n.at[2] >= grid.dims[2] {
        return;
    }
    let (lo, hi) = sdf.interval(&grid.cell_box(n.at, n.size));
    let margin = 1e-9 * (1.0 + grid.h);
    if lo > margin || hi < -margin {
        return;
    }
    if n.size == 1 {
        out.push(n.at);
    } else {
        for c in n.children() {
            visit(sdf, grid, c, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn grid_covers_bounds_with_padding() {
        let b = Aabb::new(vec3(0.0, 0.0, 0.0), vec3(10.0, 4.0, 2.0));
        let g = Grid::new(&b, 0.5, Vec3::ZERO);
        assert!(g.origin.x <= -1.0 && g.origin.y <= -1.0);
        let top = g.corner(g.dims[0], g.dims[1], g.dims[2]);
        assert!(top.x >= 11.0 && top.y >= 5.0 && top.z >= 3.0);
        assert!(g.root.is_power_of_two() && g.root >= *g.dims.iter().max().unwrap());
    }

    #[test]
    fn every_sign_change_cell_is_found() {
        let part = Sdf::sphere(3.0)
            .union(&Sdf::cuboid(2.0, 8.0, 2.0, 0.0))
            .difference(&Sdf::cylinder(0.8, 12.0).rotate_deg(90.0, 0.0, 0.0));
        let g = Grid::new(&part.bounds(), 0.4, vec3(0.3, 0.1, 0.6));
        let found: HashSet<_> = leaf_cells(&part, &g).into_iter().collect();
        let sign = |i: u32, j: u32, k: u32| part.eval(g.corner(i, j, k)) < 0.0;
        let mut crossings = 0;
        for i in 0..g.dims[0] {
            for j in 0..g.dims[1] {
                for k in 0..g.dims[2] {
                    let s0 = sign(i, j, k);
                    let mixed = (0..8u32)
                        .any(|c| sign(i + (c & 1), j + (c >> 1 & 1), k + (c >> 2 & 1)) != s0);
                    if mixed {
                        crossings += 1;
                        assert!(found.contains(&[i, j, k]), "missed cell {i},{j},{k}");
                    }
                }
            }
        }
        assert!(crossings > 100);
        assert!(found.len() < (g.dims[0] * g.dims[1] * g.dims[2]) as usize / 4);
    }
}
