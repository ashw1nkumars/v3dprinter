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
}

impl Validation {
    pub fn is_valid(&self) -> bool {
        self.problems().is_empty()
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
    let mut v = Validation {
        triangles: mesh.triangles.len(),
        ..Default::default()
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
    v.euler = v.vertices as i64 - v.edges as i64 + v.triangles as i64 - v.bad_triangles as i64;

    v.nonmanifold_vertices = count_nonmanifold_vertices(mesh, n as usize);
    v.volume = mesh.signed_volume();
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

    #[test]
    fn empty_mesh_is_invalid() {
        let v = validate(&Mesh::default());
        assert!(!v.is_valid());
    }
}
