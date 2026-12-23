//! Core of v3dprinter: math, signed distance fields, meshing and export.
//! Units are millimetres and Z is up.

pub mod math;
pub mod mesh;
mod par;
pub mod sdf;

pub use math::{vec3, Aabb, Mat3, Vec3};
pub use mesh::{mesh_sdf, Mesh, MeshError, MeshOptions, Validation};
pub use sdf::{Profile, Sdf};
