//! Manifold dual contouring of a signed distance field.

mod dual;
mod octree;
mod patch;
mod qef;
mod validate;

use crate::math::{vec3, Aabb, Vec3};
use crate::sdf::Sdf;
pub use validate::Validation;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Debug)]
pub struct MeshOptions {
    /// Cell size in millimetres. Default: the longest side of the bounding box over 160.
    pub cell_size: Option<f64>,
    /// How many shifted grids to try when a mesh fails validation (at least 1).
    pub attempts: usize,
}

impl Default for MeshOptions {
    fn default() -> MeshOptions {
        MeshOptions {
            cell_size: None,
            attempts: SHIFTS.len(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum MeshError {
    /// The field has no inside, so there is nothing to mesh.
    Empty,
}

impl std::fmt::Display for MeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MeshError::Empty => write!(f, "the part is empty: there is no volume to mesh"),
        }
    }
}

impl std::error::Error for MeshError {}

/// The finest octree level is capped at this many cells per axis.
pub const MAX_CELLS_PER_AXIS: f64 = 500.0;
const DEFAULT_CELLS: f64 = 160.0;

/// Grid shifts (fractions of a cell) tried in turn. The first one that gives a valid mesh wins.
/// The cell patches and the face flips make a valid mesh the normal outcome (the fuzz test
/// checks that the first grid alone suffices); the shifts are a safety net that samples the
/// field at different places should a degenerate configuration slip through.
const SHIFTS: [[f64; 3]; 4] = [
    [0.0137, 0.0219, 0.0311],
    [0.31, 0.17, 0.43],
    [0.62, 0.46, 0.21],
    [0.13, 0.77, 0.58],
];

impl Mesh {
    pub fn validate(&self) -> Validation {
        validate::validate(self)
    }

    pub fn vertex(&self, i: u32) -> Vec3 {
        let p = self.positions[i as usize];
        vec3(p[0] as f64, p[1] as f64, p[2] as f64)
    }

    pub fn triangle_points(&self, t: usize) -> [Vec3; 3] {
        let tri = self.triangles[t];
        [
            self.vertex(tri[0]),
            self.vertex(tri[1]),
            self.vertex(tri[2]),
        ]
    }

    pub fn signed_volume(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| {
                let [a, b, c] = self.triangle_points(t);
                a.dot(b.cross(c))
            })
            .sum::<f64>()
            / 6.0
    }

    /// Put the bottom exactly on `z`: vertices that dipped below it (the mesher places a vertex
    /// anywhere inside its cell) are moved up onto the plane. Connectivity is untouched.
    pub fn clamp_min_z(&mut self, z: f32) {
        for p in &mut self.positions {
            p[2] = p[2].max(z);
        }
    }

    pub fn bounds(&self) -> Option<Aabb> {
        let mut it = (0..self.positions.len() as u32).map(|i| self.vertex(i));
        let first = it.next()?;
        Some(it.fold(Aabb::new(first, first), |b, p| {
            Aabb::new(b.min.min(p), b.max.max(p))
        }))
    }
}

/// Mesh the part. The result is validated; if the first grid gives an invalid mesh a few
/// shifted grids are tried, and the last attempt is returned as is when none validates (the
/// caller can see why through `Mesh::validate`).
pub fn mesh_sdf(sdf: &Sdf, opts: &MeshOptions) -> Result<Mesh, MeshError> {
    let bounds = sdf.bounds();
    let extent = bounds.size().max_elem();
    if extent <= 0.0 || !extent.is_finite() {
        return Err(MeshError::Empty);
    }
    let h = opts
        .cell_size
        .filter(|h| *h > 0.0 && h.is_finite())
        .unwrap_or(extent / DEFAULT_CELLS)
        .max(extent / MAX_CELLS_PER_AXIS);
    let mut last = Mesh::default();
    for shift in SHIFTS.iter().take(opts.attempts.clamp(1, SHIFTS.len())) {
        let grid = octree::Grid::new(&bounds, h, vec3(shift[0], shift[1], shift[2]));
        last = dual::contour(sdf, &grid);
        if last.triangles.is_empty() {
            return Err(MeshError::Empty);
        }
        if last.validate().is_valid() {
            break;
        }
    }
    Ok(last)
}
