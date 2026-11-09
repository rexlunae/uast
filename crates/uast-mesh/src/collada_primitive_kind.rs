//! The kinds of COLLADA geometric primitive.

use serde::{Deserialize, Serialize};

use crate::PrimitiveMode;

/// The element a COLLADA `mesh` gathers its faces or lines with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColladaPrimitiveKind {
    Lines,
    Linestrips,
    Polygons,
    Polylist,
    Triangles,
    Trifans,
    Tristrips,
}

impl ColladaPrimitiveKind {
    pub const ALL: [Self; 7] = [
        Self::Lines,
        Self::Linestrips,
        Self::Polygons,
        Self::Polylist,
        Self::Triangles,
        Self::Trifans,
        Self::Tristrips,
    ];

    /// The element's name, `triangles`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lines => "lines",
            Self::Linestrips => "linestrips",
            Self::Polygons => "polygons",
            Self::Polylist => "polylist",
            Self::Triangles => "triangles",
            Self::Trifans => "trifans",
            Self::Tristrips => "tristrips",
        }
    }

    /// The kind an element name names, the inverse of
    /// [`ColladaPrimitiveKind::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The glTF topology this kind is, where there is one; polygons of any
    /// number of sides have none.
    pub const fn mode(self) -> Option<PrimitiveMode> {
        match self {
            Self::Lines => Some(PrimitiveMode::Lines),
            Self::Linestrips => Some(PrimitiveMode::LineStrip),
            Self::Triangles => Some(PrimitiveMode::Triangles),
            Self::Trifans => Some(PrimitiveMode::TriangleFan),
            Self::Tristrips => Some(PrimitiveMode::TriangleStrip),
            Self::Polygons | Self::Polylist => None,
        }
    }

    /// The vertices each of `count` primitives has, for the kinds whose
    /// `<p>` holds them all at a fixed size.
    pub const fn fixed_vertices(self) -> Option<u64> {
        match self {
            Self::Lines => Some(2),
            Self::Triangles => Some(3),
            _ => None,
        }
    }

    /// The fewest vertices one `<p>` of a strip, fan or polygon may have.
    pub const fn least_vertices(self) -> u64 {
        match self {
            Self::Lines | Self::Linestrips => 2,
            _ => 3,
        }
    }
}
