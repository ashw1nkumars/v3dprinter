//! Cell topology for manifold dual contouring.
//!
//! A cell has 8 corners (bit c = x + 2y + 4z, set when inside) and 12 edges. The surface
//! crossing the cell is described by closed loops on the cell faces: on every face the
//! crossing edges are paired up, and where a face is ambiguous (opposite corners inside) each
//! inside corner is cut off on its own. That rule only looks at the face, so two cells sharing
//! a face always agree. Each loop becomes one surface patch with one vertex, so pinched cells
//! split instead of fusing.

use std::sync::OnceLock;

/// Edge id: axis `a` and the offsets `(ob, oc)` along axes `b = a + 1` and `c = a + 2` (mod 3).
pub const fn edge_id(a: usize, ob: usize, oc: usize) -> usize {
    a * 4 + ob + 2 * oc
}

/// The two corner indices (low, high) of an edge.
pub fn edge_corners(e: usize) -> (usize, usize) {
    let a = e / 4;
    let (ob, oc) = (e % 2, (e / 2) % 2);
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let mut lo = [0usize; 3];
    lo[b] = ob;
    lo[c] = oc;
    let mut hi = lo;
    hi[a] = 1;
    (corner_index(lo), corner_index(hi))
}

fn corner_index(c: [usize; 3]) -> usize {
    c[0] + 2 * c[1] + 4 * c[2]
}

fn edge_between(c1: usize, c2: usize) -> usize {
    (0..12)
        .find(|&e| {
            let (lo, hi) = edge_corners(e);
            (lo, hi) == (c1.min(c2), c1.max(c2))
        })
        .expect("corners are not adjacent")
}

pub struct PatchTable {
    /// For each corner mask and face-flip bits: the patch holding each crossing edge, or -1.
    patch_of_edge: Vec<[i8; 12]>,
    patch_count: Vec<u8>,
}

impl PatchTable {
    pub fn patch_of_edge(&self, mask: u8, flips: u8) -> &[i8; 12] {
        &self.patch_of_edge[mask as usize * 64 + flips as usize]
    }

    pub fn patch_count(&self, mask: u8, flips: u8) -> u8 {
        self.patch_count[mask as usize * 64 + flips as usize]
    }
}

pub fn table() -> &'static PatchTable {
    static TABLE: OnceLock<PatchTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = PatchTable {
            patch_of_edge: Vec::with_capacity(256 * 64),
            patch_count: Vec::with_capacity(256 * 64),
        };
        for mask in 0..256usize {
            for flips in 0..64u8 {
                let (p, n) = patches(mask, flips);
                t.patch_of_edge.push(p);
                t.patch_count.push(n);
            }
        }
        t
    })
}

/// Face `f` at side `s` (0 low, 1 high): its four corners in ring order and the four edges
/// between consecutive corners (edge `i` joins corner `i` and corner `i + 1`).
pub fn face_ring(f: usize, s: usize) -> ([usize; 4], [usize; 4]) {
    let (u, v) = ((f + 1) % 3, (f + 2) % 3);
    let corner = |du: usize, dv: usize| {
        let mut c = [0usize; 3];
        c[f] = s;
        c[u] = du;
        c[v] = dv;
        corner_index(c)
    };
    let ring = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
    let edges = std::array::from_fn(|i| edge_between(ring[i], ring[(i + 1) % 4]));
    (ring, edges)
}

/// Pairs of ring-edge indices joined by a surface segment on this face. Each inside corner is
/// cut off on its own on an ambiguous face, or each outside corner when `flipped`.
pub fn face_segments(mask: usize, f: usize, s: usize, flipped: bool) -> Vec<(usize, usize)> {
    let (ring, _) = face_ring(f, s);
    let inside = |c: usize| mask >> c & 1 == 1;
    let crossing = |i: usize| inside(ring[i]) != inside(ring[(i + 1) % 4]);
    let cross: Vec<usize> = (0..4).filter(|&i| crossing(i)).collect();
    match cross.len() {
        2 => vec![(cross[0], cross[1])],
        4 => (0..4)
            .filter(|&i| inside(ring[i]) != flipped)
            .map(|i| ((i + 3) % 4, i))
            .collect(),
        _ => Vec::new(),
    }
}

fn patches(mask: usize, flips: u8) -> ([i8; 12], u8) {
    let inside = |c: usize| mask >> c & 1 == 1;
    let crossing = |e: usize| {
        let (lo, hi) = edge_corners(e);
        inside(lo) != inside(hi)
    };
    let mut links: [Vec<usize>; 12] = Default::default();
    for f in 0..3 {
        for s in 0..2 {
            let (_, edges) = face_ring(f, s);
            let flipped = flips >> (f * 2 + s) & 1 == 1;
            for (a, b) in face_segments(mask, f, s, flipped) {
                links[edges[a]].push(edges[b]);
                links[edges[b]].push(edges[a]);
            }
        }
    }
    let mut patch_of_edge = [-1i8; 12];
    let mut next = 0i8;
    for e in 0..12 {
        if !crossing(e) || patch_of_edge[e] >= 0 {
            continue;
        }
        let mut stack = vec![e];
        patch_of_edge[e] = next;
        while let Some(x) = stack.pop() {
            for &y in &links[x] {
                if patch_of_edge[y] < 0 {
                    patch_of_edge[y] = next;
                    stack.push(y);
                }
            }
        }
        next += 1;
    }
    (patch_of_edge, next as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_corners_differ_along_the_edge_axis() {
        for e in 0..12 {
            let (lo, hi) = edge_corners(e);
            assert_eq!(hi - lo, 1 << (e / 4));
            assert_eq!(lo >> (e / 4) & 1, 0);
        }
        let mut all: Vec<_> = (0..12).map(edge_corners).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 12);
    }

    #[test]
    fn empty_and_full_cells_have_no_patches() {
        let t = table();
        assert_eq!(t.patch_count(0, 0), 0);
        assert_eq!(t.patch_count(255, 0), 0);
    }

    #[test]
    fn single_corner_is_one_triangle_patch() {
        let t = table();
        assert_eq!(t.patch_count(1, 0), 1);
        assert_eq!(t.patch_of_edge(1, 0).iter().filter(|&&p| p == 0).count(), 3);
    }

    #[test]
    fn opposite_corners_split_into_two_patches() {
        assert_eq!(table().patch_count(0b1000_0001, 0), 2);
    }

    #[test]
    fn every_crossing_edge_gets_a_patch_for_every_flip_choice() {
        let t = table();
        for mask in 1..255u8 {
            let crossing = (0..12)
                .filter(|&e| {
                    let (lo, hi) = edge_corners(e);
                    (mask >> lo & 1) != (mask >> hi & 1)
                })
                .count();
            for flips in 0..64u8 {
                let p = t.patch_of_edge(mask, flips);
                assert_eq!(
                    crossing,
                    p.iter().filter(|&&x| x >= 0).count(),
                    "mask {mask:08b}"
                );
                assert!(t.patch_count(mask, flips) >= 1);
            }
        }
    }

    #[test]
    fn ring_of_six_corners_splits_into_two_disks() {
        // all corners but two opposite ones: two triangle loops around the missing corners
        assert_eq!(table().patch_count(0b0111_1110, 0), 2);
    }

    #[test]
    fn flipping_an_ambiguous_face_changes_how_the_cell_splits() {
        // inside corners 0 and 3 on the bottom face (z = 0) are diagonal; the rest of the cell
        // is outside. Separating inside corners gives 2 patches; separating outside corners
        // joins them through the face into 1.
        let mask = 0b0000_1001u8;
        assert_eq!(table().patch_count(mask, 0), 2);
        assert_eq!(table().patch_count(mask, 1 << 4), 1);
    }
}
