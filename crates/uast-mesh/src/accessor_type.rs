//! The shape of one accessor element.

use serde::{Deserialize, Serialize};

use crate::ComponentType;

/// The shape of one accessor element, glTF's `type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AccessorType {
    Scalar,
    Vec2,
    Vec3,
    Vec4,
    Mat2,
    Mat3,
    Mat4,
}

impl AccessorType {
    /// Every type.
    pub const ALL: [Self; 7] = [
        Self::Scalar,
        Self::Vec2,
        Self::Vec3,
        Self::Vec4,
        Self::Mat2,
        Self::Mat3,
        Self::Mat4,
    ];

    /// The name glTF writes, `VEC3`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Scalar => "SCALAR",
            Self::Vec2 => "VEC2",
            Self::Vec3 => "VEC3",
            Self::Vec4 => "VEC4",
            Self::Mat2 => "MAT2",
            Self::Mat3 => "MAT3",
            Self::Mat4 => "MAT4",
        }
    }

    /// The type a name names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Components per element.
    pub const fn components(self) -> u64 {
        match self {
            Self::Scalar => 1,
            Self::Vec2 => 2,
            Self::Vec3 => 3,
            Self::Vec4 | Self::Mat2 => 4,
            Self::Mat3 => 9,
            Self::Mat4 => 16,
        }
    }

    /// Bytes per element. A matrix column starts on a four-byte boundary
    /// (glTF 2.0 §3.6.2.4), so a `MAT2` of bytes takes 8 and a `MAT3` of
    /// shorts takes 24.
    pub const fn element_size(self, component: ComponentType) -> u64 {
        let size = component.size();
        match self {
            Self::Mat2 | Self::Mat3 | Self::Mat4 => {
                let rows = match self {
                    Self::Mat2 => 2,
                    Self::Mat3 => 3,
                    _ => 4,
                };
                let column = (rows * size).div_ceil(4) * 4;
                rows * column
            }
            _ => self.components() * size,
        }
    }
}
