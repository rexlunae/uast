//! The entry point: bytes in, a mesh tree out.

use serde::{Deserialize, Serialize};
use uast_core::{Tree, Uast};

use crate::{MeshDocument, MeshError, MeshFormat, MeshLimits};

/// A reader for STL, OBJ, PLY, OFF and glTF into the `mesh` dialect.
///
/// Text is lossless by token and binary by byte span: either way every byte
/// of the file is in exactly one token, so the tree accounts for the whole
/// file. Faces are checked against the vertices they name, and the counts a
/// header declares are checked against [`MeshLimits`] before anything is
/// read.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshParser {
    pub limits: MeshLimits,
}

impl MeshParser {
    /// A reader with `limits` in place of the defaults.
    pub fn with_limits(limits: MeshLimits) -> Self {
        Self { limits }
    }

    /// Reads `bytes` in the format their content shows
    /// ([`MeshFormat::detect`]).
    pub fn read(&self, bytes: &[u8]) -> Result<MeshDocument, MeshError> {
        let format = MeshFormat::detect(bytes).ok_or(MeshError::Unrecognized)?;
        // An STL header is 80 free bytes, which can spell a GLB header. When
        // the bytes fit both, they are GLB only if they read as one.
        if format == MeshFormat::Gltf && crate::stl::binary_length_matches(bytes) {
            return self
                .read_as(MeshFormat::Gltf, bytes)
                .or_else(|_| self.read_as(MeshFormat::Stl, bytes));
        }
        self.read_as(format, bytes)
    }

    /// Reads `bytes` as `format`, for a caller that knows it from the file
    /// name or elsewhere.
    pub fn read_as(&self, format: MeshFormat, bytes: &[u8]) -> Result<MeshDocument, MeshError> {
        match format {
            MeshFormat::Stl => crate::stl::read(bytes, self.limits),
            MeshFormat::Obj => crate::obj::read(bytes, self.limits),
            MeshFormat::Ply => crate::ply::read(bytes, self.limits),
            MeshFormat::Off => crate::off::read(bytes, self.limits),
            MeshFormat::Gltf => {
                let document = crate::GltfParser::with_limits(self.limits).read(bytes)?;
                Ok(MeshDocument::from(document))
            }
        }
    }

    /// Reads `bytes` with the default limits into a tree.
    pub fn parse_tree(bytes: &[u8]) -> Result<Tree, MeshError> {
        Self::default().read(bytes).map(|document| document.tree)
    }

    /// Reads `bytes` with the default limits into the envelope.
    pub fn parse(bytes: &[u8]) -> Result<Uast, MeshError> {
        Self::parse_tree(bytes).map(Uast::Tree)
    }
}
