//! Dual contouring on the leaf cells found by the octree walk.

use super::octree::{leaf_cells, Grid};
use super::patch::{edge_corners, edge_id, face_ring, face_segments, table};
use super::{qef, Mesh};
use crate::math::{vec3, Vec3};
use crate::par;
use crate::sdf::Sdf;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
struct Fx(u64);

impl Hasher for Fx {
    fn finish(&self) -> u64 {
        // spread the entropy into the low bits too: the table indexes with them
        let h = self.0;
        (h ^ (h >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93) ^ (h >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;

fn pack(c: [u32; 3]) -> u64 {
    (c[0] as u64) << 42 | (c[1] as u64) << 21 | c[2] as u64
}

struct Cell {
    at: [u32; 3],
    corners: [u32; 8],
    mask: u8,
    /// One bit per face (`axis * 2 + side`): resolve that ambiguous face the other way.
    flips: u8,
}

struct CrossEdge {
    low: [u32; 3],
    axis: usize,
    f_low: f64,
    f_high: f64,
}

struct Hit {
    pos: Vec3,
    normal: Vec3,
}

pub fn contour(sdf: &Sdf, grid: &Grid) -> Mesh {
    let leaves = leaf_cells(sdf, grid);

    let mut corner_ids: FxMap<u64, u32> = FxMap::default();
    let mut corner_pos: Vec<[u32; 3]> = Vec::new();
    let mut cells: Vec<Cell> = Vec::with_capacity(leaves.len());
    for at in &leaves {
        let mut corners = [0u32; 8];
        for (c, id) in corners.iter_mut().enumerate() {
            let g = [
                at[0] + (c as u32 & 1),
                at[1] + (c as u32 >> 1 & 1),
                at[2] + (c as u32 >> 2 & 1),
            ];
            *id = *corner_ids.entry(pack(g)).or_insert_with(|| {
                corner_pos.push(g);
                corner_pos.len() as u32 - 1
            });
        }
        cells.push(Cell {
            at: *at,
            corners,
            mask: 0,
            flips: 0,
        });
    }
    let values = par::map(&corner_pos, |g| sdf.eval(grid.corner(g[0], g[1], g[2])));

    for cell in &mut cells {
        for c in 0..8 {
            if values[cell.corners[c] as usize] < 0.0 {
                cell.mask |= 1 << c;
            }
        }
    }
    cells.retain(|c| c.mask != 0 && c.mask != 255);

    let mut edge_ids: FxMap<u64, u32> = FxMap::default();
    let mut edges: Vec<CrossEdge> = Vec::new();
    for cell in &cells {
        for e in 0..12 {
            let (lo, hi) = edge_corners(e);
            if (cell.mask >> lo & 1) == (cell.mask >> hi & 1) {
                continue;
            }
            let axis = e / 4;
            let low = corner_at(cell.at, lo);
            let key = pack(low) * 3 + axis as u64;
            edge_ids.entry(key).or_insert_with(|| {
                edges.push(CrossEdge {
                    low,
                    axis,
                    f_low: values[cell.corners[lo] as usize],
                    f_high: values[cell.corners[hi] as usize],
                });
                edges.len() as u32 - 1
            });
        }
    }
    let hits = par::map(&edges, |e| edge_hit(sdf, grid, e));

    let tab = table();
    let cell_index: FxMap<u64, u32> = cells
        .iter()
        .enumerate()
        .map(|(i, c)| (pack(c.at), i as u32))
        .collect();
    resolve_ambiguous_faces(&mut cells, &cell_index);

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut vertex_start = Vec::with_capacity(cells.len());
    for cell in &cells {
        vertex_start.push(positions.len() as u32);
        // Keep vertices strictly inside their cell: two cells can never put a vertex at the
        // same position, which a slicer would weld into a pinch.
        let inset = Vec3::splat(grid.h * 1e-3);
        let lo = grid.corner(cell.at[0], cell.at[1], cell.at[2]) + inset;
        let hi = lo - inset + Vec3::splat(grid.h) - inset;
        let patch_of_edge = tab.patch_of_edge(cell.mask, cell.flips);
        let first_in_cell = positions.len();
        for patch in 0..tab.patch_count(cell.mask, cell.flips) as i8 {
            let (mut pts, mut nrm) = (Vec::new(), Vec::new());
            for (e, &p) in patch_of_edge.iter().enumerate() {
                if p != patch {
                    continue;
                }
                let (lo_c, _) = edge_corners(e);
                let key = pack(corner_at(cell.at, lo_c)) * 3 + (e / 4) as u64;
                let hit = &hits[edge_ids[&key] as usize];
                pts.push(hit.pos);
                nrm.push(hit.normal);
            }
            let mut p = qef::solve(&pts, &nrm, lo, hi);
            // Patches of one cell that solve to the same point (clamped to the same corner)
            // are moved apart, again so that no two vertices share a position.
            let step = grid.h * 2e-4;
            let mut dir = 0;
            let as_f32 = |p: Vec3| [p.x as f32, p.y as f32, p.z as f32];
            while positions[first_in_cell..].contains(&as_f32(p)) && dir < 8 {
                let sign = |bit: usize| if dir >> bit & 1 == 1 { -1.0 } else { 1.0 };
                p = (p + vec3(sign(0), sign(1), sign(2)) * step).max(lo).min(hi);
                dir += 1;
            }
            positions.push(as_f32(p));
        }
    }

    // Cell offsets around an edge, counter-clockwise seen from +axis.
    const AROUND: [(i64, i64); 4] = [(0, 0), (-1, 0), (-1, -1), (0, -1)];
    let mut triangles = Vec::with_capacity(edges.len() * 2);
    'edges: for (ei, edge) in edges.iter().enumerate() {
        let a = edge.axis;
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        let mut quad = [0u32; 4];
        for (q, &(db, dc)) in AROUND.iter().enumerate() {
            let mut at = [0i64; 3];
            at[a] = edge.low[a] as i64;
            at[b] = edge.low[b] as i64 + db;
            at[c] = edge.low[c] as i64 + dc;
            if at.iter().any(|&v| v < 0) {
                continue 'edges;
            }
            let at = [at[0] as u32, at[1] as u32, at[2] as u32];
            let Some(&ci) = cell_index.get(&pack(at)) else {
                continue 'edges;
            };
            let cell = &cells[ci as usize];
            let local = edge_id(a, (-db) as usize, (-dc) as usize);
            let patch = tab.patch_of_edge(cell.mask, cell.flips)[local];
            if patch < 0 {
                continue 'edges;
            }
            quad[q] = vertex_start[ci as usize] + patch as u32;
        }
        if edge.f_low >= 0.0 {
            quad.reverse();
        }
        push_quad(&mut triangles, &positions, quad, hits[ei].normal);
    }
    Mesh {
        positions,
        triangles,
    }
}

/// Where an ambiguous face (opposite corners inside) is resolved the default way, two
/// neighbouring cells can each fuse the face's two surface segments into a single patch. The
/// quads of both segments would then join the same two vertices, a doubled edge. Resolving that
/// face the other way splits the patches, so flip it (in both cells, which keeps them in
/// agreement) and look again.
fn resolve_ambiguous_faces(cells: &mut [Cell], index: &FxMap<u64, u32>) {
    let tab = table();
    for _ in 0..8 {
        let mut changed = false;
        for ai in 0..cells.len() {
            for f in 0..3 {
                let a = &cells[ai];
                let (ring, edges) = face_ring(f, 1);
                let alternating =
                    (0..4).all(|i| (a.mask >> ring[i] & 1) != (a.mask >> ring[(i + 1) % 4] & 1));
                if !alternating {
                    continue;
                }
                let mut nb = a.at;
                nb[f] += 1;
                let Some(&bi) = index.get(&pack(nb)) else {
                    continue;
                };
                let b = &cells[bi as usize];
                let (_, b_edges) = face_ring(f, 0);
                let flipped = a.flips >> (f * 2 + 1) & 1 == 1;
                let segs = face_segments(a.mask as usize, f, 1, flipped);
                let pa = tab.patch_of_edge(a.mask, a.flips);
                let pb = tab.patch_of_edge(b.mask, b.flips);
                let same = |p: &[i8; 12], es: &[usize; 4]| p[es[segs[0].0]] == p[es[segs[1].0]];
                if segs.len() == 2 && same(pa, &edges) && same(pb, &b_edges) {
                    cells[ai].flips ^= 1 << (f * 2 + 1);
                    cells[bi as usize].flips ^= 1 << (f * 2);
                    changed = true;
                }
            }
        }
        if !changed {
            return;
        }
    }
}

fn corner_at(cell: [u32; 3], corner: usize) -> [u32; 3] {
    [
        cell[0] + (corner as u32 & 1),
        cell[1] + (corner as u32 >> 1 & 1),
        cell[2] + (corner as u32 >> 2 & 1),
    ]
}

fn edge_hit(sdf: &Sdf, grid: &Grid, e: &CrossEdge) -> Hit {
    let p0 = grid.corner(e.low[0], e.low[1], e.low[2]);
    let mut d = [0.0; 3];
    d[e.axis] = grid.h;
    let dir = vec3(d[0], d[1], d[2]);
    let (mut a, mut b, mut fa, mut fb) = (0.0f64, 1.0f64, e.f_low, e.f_high);
    let mut t = 0.5;
    let tol = 1e-9 * grid.h;
    let mut side = 0;
    for _ in 0..30 {
        t = (a - fa * (b - a) / (fb - fa)).clamp(a.min(b), a.max(b));
        let ft = sdf.eval(p0 + dir * t);
        if ft.abs() < tol {
            break;
        }
        if (ft < 0.0) == (fa < 0.0) {
            a = t;
            fa = ft;
            if side == -1 {
                fb *= 0.5;
            }
            side = -1;
        } else {
            b = t;
            fb = ft;
            if side == 1 {
                fa *= 0.5;
            }
            side = 1;
        }
        if (b - a).abs() < 1e-12 {
            break;
        }
    }
    let pos = p0 + dir * t;
    let n = sdf.gradient(pos, grid.h * 0.01).normalized();
    let normal = if n == Vec3::ZERO {
        let mut axis = [0.0; 3];
        axis[e.axis] = if e.f_low < 0.0 { 1.0 } else { -1.0 };
        vec3(axis[0], axis[1], axis[2])
    } else {
        n
    };
    Hit { pos, normal }
}

/// Split the quad along the diagonal whose triangles agree best with the surface normal.
fn push_quad(out: &mut Vec<[u32; 3]>, pos: &[[f32; 3]], q: [u32; 4], normal: Vec3) {
    let p = |i: usize| {
        let v = pos[q[i] as usize];
        vec3(v[0] as f64, v[1] as f64, v[2] as f64)
    };
    let score = |a: usize, b: usize, c: usize| {
        let n = (p(b) - p(a)).cross(p(c) - p(a)).normalized();
        n.dot(normal)
    };
    let s02 = score(0, 1, 2).min(score(0, 2, 3));
    let s13 = score(1, 2, 3).min(score(1, 3, 0));
    if s02 >= s13 {
        out.push([q[0], q[1], q[2]]);
        out.push([q[0], q[2], q[3]]);
    } else {
        out.push([q[1], q[2], q[3]]);
        out.push([q[1], q[3], q[0]]);
    }
}
