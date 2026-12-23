//! Mesh validation: closed, edge-manifold, vertex-manifold, consistently oriented, outward.

use super::Mesh;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Validation {
    pub vertices: usize,
    pub edges: usize,
    pub triangles: usize,
    /// V - E + F over the vertices that are used.
    pub euler: i64,
    pub volume: f64,
    /// Edges used by one triangle only.
    pub open_edges: usize,
    /// Edges shared by more than two triangles, or by two triangles that disagree on direction.
    pub nonmanifold_edges: usize,
    /// Vertices whose triangles do not form a single fan.
    pub nonmanifold_vertices: usize,
    /// Triangles that repeat a vertex or reference a missing one.
    pub bad_triangles: usize,
    /// Open or non-manifold edges and vertices that only show once vertices at the same
    /// position are merged, as a slicer does: coincident or touching surfaces.
    pub merged_defects: usize,
    /// Connected bodies, counted after merging vertices at the same position.
    pub shells: usize,
    /// Shells with negative volume: closed voids inside the part.
    pub sealed_cavities: usize,
}

impl Validation {
    pub fn is_valid(&self) -> bool {
        self.problems().is_empty()
    }

    /// Things worth a look that do not make the mesh invalid.
    pub fn warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        if self.sealed_cavities > 0 {
            w.push(format!(
                "{} sealed internal cavities (closed voids inside the part): fine for a hollow part, but trapped powder or resin cannot escape",
                self.sealed_cavities
            ));
        }
        w
    }

    /// Plain-language reasons the mesh is not printable; empty when it is valid.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if self.triangles == 0 {
            p.push("the mesh has no triangles".to_string());
        }
        if self.bad_triangles > 0 {
            p.push(format!(
                "{} triangles repeat or miss a vertex",
                self.bad_triangles
            ));
        }
        if self.open_edges > 0 {
            p.push(format!(
                "{} open edges (the mesh is not closed)",
                self.open_edges
            ));
        }
        if self.nonmanifold_edges > 0 {
            p.push(format!(
                "{} non-manifold edges (shared by more than two faces or inconsistently oriented)",
                self.nonmanifold_edges
            ));
        }
        if self.nonmanifold_vertices > 0 {
            p.push(format!(
                "{} non-manifold vertices (faces around them do not form one fan)",
                self.nonmanifold_vertices
            ));
        }
        if self.merged_defects > 0 {
            p.push(format!(
                "{} defects appear once vertices at the same position are merged (coincident or touching surfaces)",
                self.merged_defects
            ));
        }
        if self.triangles > 0 && self.volume <= 0.0 {
            p.push(format!(
                "signed volume {:.6} is not positive (normals point inward)",
                self.volume
            ));
        }
        p
    }
}

pub fn validate(mesh: &Mesh) -> Validation {
    let t = topology(mesh);
    let mut v = Validation {
        vertices: t.vertices,
        edges: t.edges,
        triangles: mesh.triangles.len(),
        euler: t.euler,
        open_edges: t.open_edges,
        nonmanifold_edges: t.nonmanifold_edges,
        nonmanifold_vertices: t.nonmanifold_vertices,
        bad_triangles: t.bad_triangles,
        volume: mesh.signed_volume(),
        ..Default::default()
    };
    let welded = weld(mesh);
    if welded.positions.len() != mesh.positions.len() {
        let w = topology(&welded);
        let defects = w.open_edges + w.nonmanifold_edges + w.nonmanifold_vertices + w.bad_triangles;
        let before = t.open_edges + t.nonmanifold_edges + t.nonmanifold_vertices + t.bad_triangles;
        v.merged_defects = defects.saturating_sub(before);
    }
    let (shells, cavities) = shells(&welded);
    v.shells = shells;
    v.sealed_cavities = cavities;
    v
}

/// Merge vertices that sit at exactly the same position.
fn weld(mesh: &Mesh) -> Mesh {
    let mut ids: HashMap<[u32; 3], u32> = HashMap::new();
    let mut positions = Vec::new();
    let map: Vec<u32> = mesh
        .positions
        .iter()
        .map(|p| {
            *ids.entry(p.map(f32::to_bits)).or_insert_with(|| {
                positions.push(*p);
                positions.len() as u32 - 1
            })
        })
        .collect();
    let triangles = mesh
        .triangles
        .iter()
        .map(|t| t.map(|i| map.get(i as usize).copied().unwrap_or(u32::MAX)))
        .collect();
    Mesh {
        positions,
        triangles,
    }
}

/// Number of connected bodies and how many of them enclose negative volume.
fn shells(mesh: &Mesh) -> (usize, usize) {
    let n = mesh.positions.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let ok = |t: &[u32; 3]| t.iter().all(|&i| (i as usize) < n);
    for t in mesh.triangles.iter().filter(|t| ok(t)) {
        let (a, b, c) = (
            find(&mut parent, t[0] as usize),
            find(&mut parent, t[1] as usize),
            find(&mut parent, t[2] as usize),
        );
        parent[b] = a;
        let c = find(&mut parent, c);
        parent[c] = a;
    }
    let mut volume: HashMap<usize, f64> = HashMap::new();
    for (i, t) in mesh.triangles.iter().enumerate().filter(|(_, t)| ok(t)) {
        let [a, b, c] = mesh.triangle_points(i);
        let root = find(&mut parent, t[0] as usize);
        *volume.entry(root).or_default() += a.dot(b.cross(c)) / 6.0;
    }
    (volume.len(), volume.values().filter(|v| **v < 0.0).count())
}

struct Topology {
    vertices: usize,
    edges: usize,
    euler: i64,
    open_edges: usize,
    nonmanifold_edges: usize,
    nonmanifold_vertices: usize,
    bad_triangles: usize,
}

fn topology(mesh: &Mesh) -> Topology {
    let mut v = Topology {
        vertices: 0,
        edges: 0,
        euler: 0,
        open_edges: 0,
        nonmanifold_edges: 0,
        nonmanifold_vertices: 0,
        bad_triangles: 0,
    };
    let n = mesh.positions.len() as u32;
    let mut dir_count: HashMap<(u32, u32), u32> = HashMap::new();
    let mut used = vec![false; mesh.positions.len()];
    for t in &mesh.triangles {
        if t.iter().any(|&i| i >= n) || t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            v.bad_triangles += 1;
            continue;
        }
        for k in 0..3 {
            used[t[k] as usize] = true;
            *dir_count.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    v.vertices = used.iter().filter(|&&u| u).count();

    let mut seen = std::collections::HashSet::new();
    for (&(a, b), &c) in &dir_count {
        let key = (a.min(b), a.max(b));
        if !seen.insert(key) {
            continue;
        }
        v.edges += 1;
        let back = dir_count.get(&(b, a)).copied().unwrap_or(0);
        match (c, back) {
            (1, 1) => {}
            _ if c + back == 1 => v.open_edges += 1,
            _ => v.nonmanifold_edges += 1,
        }
    }
    v.euler = v.vertices as i64 - v.edges as i64 + (mesh.triangles.len() - v.bad_triangles) as i64;
    v.nonmanifold_vertices = count_nonmanifold_vertices(mesh, n as usize);
    v
}

/// The link of a vertex (the edges opposite it in its triangles) must be one closed cycle.
fn count_nonmanifold_vertices(mesh: &Mesh, n: usize) -> usize {
    let mut link: Vec<Vec<(u32, u32)>> = vec![Vec::new(); n];
    for t in &mesh.triangles {
        if t.iter().any(|&i| i as usize >= n) || t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            continue;
        }
        for k in 0..3 {
            link[t[k] as usize].push((t[(k + 1) % 3], t[(k + 2) % 3]));
        }
    }
    let mut bad = 0;
    for edges in &link {
        if edges.is_empty() {
            continue;
        }
        let next: HashMap<u32, u32> = edges.iter().copied().collect();
        if next.len() != edges.len() {
            bad += 1;
            continue;
        }
        let start = edges[0].0;
        let (mut cur, mut steps) = (start, 0);
        while let Some(&nx) = next.get(&cur) {
            cur = nx;
            steps += 1;
            if cur == start || steps > edges.len() {
                break;
            }
        }
        if cur != start || steps != edges.len() {
            bad += 1;
        }
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tetra() -> Mesh {
        Mesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        }
    }

    #[test]
    fn tetrahedron_is_valid() {
        let v = validate(&tetra());
        assert!(v.is_valid(), "{:?}", v.problems());
        assert_eq!((v.vertices, v.edges, v.triangles, v.euler), (4, 6, 4, 2));
        assert!((v.volume - 1.0 / 6.0).abs() < 1e-9);
    }

    #[test]
    fn missing_face_is_open() {
        let mut m = tetra();
        m.triangles.pop();
        let v = validate(&m);
        assert_eq!(v.open_edges, 3);
        assert!(!v.is_valid());
    }

    #[test]
    fn flipped_face_is_inconsistent() {
        let mut m = tetra();
        m.triangles[3] = [1, 3, 2];
        let v = validate(&m);
        assert!(v.nonmanifold_edges > 0 && !v.is_valid());
    }

    #[test]
    fn inward_normals_have_negative_volume() {
        let mut m = tetra();
        for t in &mut m.triangles {
            t.swap(1, 2);
        }
        let v = validate(&m);
        assert!(v.volume < 0.0);
        assert!(v.problems().iter().any(|p| p.contains("not positive")));
    }

    #[test]
    fn two_tetrahedra_touching_at_a_vertex_are_not_vertex_manifold() {
        let mut m = tetra();
        let base = m.positions.len() as u32;
        // second tetrahedron shares vertex 0 by index
        m.positions
            .extend([[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]]);
        let (a, b, c) = (base, base + 1, base + 2);
        m.triangles
            .extend([[0, a, b], [0, b, c], [0, c, a], [a, c, b]]);
        let v = validate(&m);
        assert_eq!(v.nonmanifold_vertices, 1);
        assert_eq!(v.open_edges + v.nonmanifold_edges, 0);
        assert!(!v.is_valid());
    }

    fn cube(at: f32, size: f32, inward: bool) -> Mesh {
        let p = |x: f32, y: f32, z: f32| [at + x * size, y * size, z * size];
        let positions = vec![
            p(0.0, 0.0, 0.0),
            p(1.0, 0.0, 0.0),
            p(1.0, 1.0, 0.0),
            p(0.0, 1.0, 0.0),
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 1.0),
            p(1.0, 1.0, 1.0),
            p(0.0, 1.0, 1.0),
        ];
        let mut triangles = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        if inward {
            for t in &mut triangles {
                t.swap(1, 2);
            }
        }
        Mesh {
            positions,
            triangles,
        }
    }

    fn join(a: &Mesh, b: &Mesh) -> Mesh {
        let base = a.positions.len() as u32;
        Mesh {
            positions: [a.positions.clone(), b.positions.clone()].concat(),
            triangles: a
                .triangles
                .iter()
                .cloned()
                .chain(b.triangles.iter().map(|t| t.map(|i| i + base)))
                .collect(),
        }
    }

    #[test]
    fn single_cube_is_one_shell() {
        let v = validate(&cube(0.0, 1.0, false));
        assert!(v.is_valid(), "{:?}", v.problems());
        assert_eq!((v.shells, v.sealed_cavities, v.merged_defects), (1, 0, 0));
    }

    #[test]
    fn cubes_sharing_a_face_are_reported_once_vertices_are_merged() {
        // two valid cubes whose touching faces share positions: coincident internal walls
        let m = join(&cube(0.0, 1.0, false), &cube(1.0, 1.0, false));
        let v = validate(&m);
        assert!(v.merged_defects > 0 && !v.is_valid());
        assert!(v.problems().iter().any(|p| p.contains("merged")));
    }

    #[test]
    fn separate_cubes_are_two_valid_shells() {
        let v = validate(&join(&cube(0.0, 1.0, false), &cube(3.0, 1.0, false)));
        assert!(v.is_valid(), "{:?}", v.problems());
        assert_eq!(v.shells, 2);
    }

    #[test]
    fn a_closed_void_is_a_warning_not_an_error() {
        let mut inner = cube(0.25, 0.5, true);
        for p in &mut inner.positions {
            p[1] += 0.25;
            p[2] += 0.25;
        }
        let v = validate(&join(&cube(0.0, 1.0, false), &inner));
        assert!(v.is_valid(), "{:?}", v.problems());
        assert_eq!((v.shells, v.sealed_cavities), (2, 1));
        assert!(v.warnings()[0].contains("sealed internal cavities"));
    }

    #[test]
    fn empty_mesh_is_invalid() {
        let v = validate(&Mesh::default());
        assert!(!v.is_valid());
    }
}
