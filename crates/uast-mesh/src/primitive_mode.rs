//! The topology of a glTF primitive.

use serde::{Deserialize, Serialize};

/// The topology of a glTF primitive, its `mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PrimitiveMode {
    Points,
    Lines,
    LineLoop,
    LineStrip,
    Triangles,
    TriangleStrip,
    TriangleFan,
}

impl PrimitiveMode {
    /// The mode a code names; `4`, triangles, is the default.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Points,
            1 => Self::Lines,
            2 => Self::LineLoop,
            3 => Self::LineStrip,
            4 => Self::Triangles,
            5 => Self::TriangleStrip,
            6 => Self::TriangleFan,
            _ => return None,
        })
    }

    /// The faces `indices` make in this mode: none for points and lines, and
    /// triangles for the rest, with a strip's winding kept consistent.
    pub fn faces(self, indices: &[usize]) -> Vec<Vec<usize>> {
        match self {
            Self::Triangles => indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.to_vec())
                .collect(),
            Self::TriangleStrip => indices
                .windows(3)
                .enumerate()
                .map(|(i, w)| {
                    if i % 2 == 0 {
                        vec![w[0], w[1], w[2]]
                    } else {
                        vec![w[1], w[0], w[2]]
                    }
                })
                .collect(),
            Self::TriangleFan => match indices.split_first() {
                Some((&hub, rest)) => rest.windows(2).map(|w| vec![hub, w[0], w[1]]).collect(),
                None => Vec::new(),
            },
            Self::Points | Self::Lines | Self::LineLoop | Self::LineStrip => Vec::new(),
        }
    }
}
