//! Mesh writers. Every writer refuses a mesh that is not a closed oriented 2-manifold.

mod glb;
mod stl;
mod threemf;

use crate::mesh::Mesh;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    StlBinary,
    StlAscii,
    ThreeMf,
    Glb,
}

#[derive(Debug, PartialEq)]
pub enum ExportError {
    /// The mesh failed validation; the strings say why.
    Invalid(Vec<String>),
    Write(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::Invalid(why) => write!(
                f,
                "refusing to write a mesh that would not print: {}",
                why.join("; ")
            ),
            ExportError::Write(e) => write!(f, "could not write the file: {e}"),
        }
    }
}

impl std::error::Error for ExportError {}

impl Format {
    /// Format for a file extension (`stl` means binary STL).
    pub fn from_extension(ext: &str) -> Option<Format> {
        match ext.to_ascii_lowercase().as_str() {
            "stl" => Some(Format::StlBinary),
            "3mf" => Some(Format::ThreeMf),
            "glb" => Some(Format::Glb),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::StlBinary | Format::StlAscii => "stl",
            Format::ThreeMf => "3mf",
            Format::Glb => "glb",
        }
    }
}

/// Serialise the mesh after checking it is valid.
pub fn export(mesh: &Mesh, format: Format) -> Result<Vec<u8>, ExportError> {
    let problems = mesh.validate().problems();
    if !problems.is_empty() {
        return Err(ExportError::Invalid(problems));
    }
    match format {
        Format::StlBinary => Ok(stl::binary(mesh)),
        Format::StlAscii => Ok(stl::ascii(mesh).into_bytes()),
        Format::ThreeMf => threemf::write(mesh),
        Format::Glb => Ok(glb::write(mesh)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_map_to_formats() {
        assert_eq!(Format::from_extension("STL"), Some(Format::StlBinary));
        assert_eq!(Format::from_extension("3mf"), Some(Format::ThreeMf));
        assert_eq!(Format::from_extension("glb"), Some(Format::Glb));
        assert_eq!(Format::from_extension("obj"), None);
    }

    #[test]
    fn invalid_meshes_are_refused_with_reasons() {
        let open = Mesh {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        };
        for f in [
            Format::StlBinary,
            Format::StlAscii,
            Format::ThreeMf,
            Format::Glb,
        ] {
            match export(&open, f) {
                Err(ExportError::Invalid(why)) => {
                    assert!(why.iter().any(|w| w.contains("open edges")))
                }
                other => panic!("expected refusal, got {other:?}"),
            }
        }
    }
}
