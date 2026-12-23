//! Core of v3dprinter: math, signed distance fields, meshing and export.
//! Units are millimetres and Z is up.

pub mod export;
pub mod math;
pub mod measure;
pub mod mesh;
mod par;
pub mod sdf;

pub use export::{export, ExportError, Format};
pub use math::{vec3, Aabb, Mat3, Vec3};
pub use measure::{cross_section, mesh_stats, ray_hits, MeshStats, RayHit, Section, PLA_DENSITY};
pub use mesh::{mesh_sdf, Mesh, MeshError, MeshOptions, Validation};
pub use sdf::{Profile, Sdf};
