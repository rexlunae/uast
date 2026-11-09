//! The profiles of X3D.

use serde::{Deserialize, Serialize};

/// The set of components an X3D scene declares it needs, its `profile`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum X3dProfile {
    Core,
    Interchange,
    #[serde(rename = "CADInterchange")]
    CadInterchange,
    Interactive,
    Immersive,
    #[serde(rename = "MPEG4Interactive")]
    Mpeg4Interactive,
    MedicalInterchange,
    Full,
}

impl X3dProfile {
    pub const ALL: [Self; 8] = [
        Self::Core,
        Self::Interchange,
        Self::CadInterchange,
        Self::Interactive,
        Self::Immersive,
        Self::Mpeg4Interactive,
        Self::MedicalInterchange,
        Self::Full,
    ];

    /// The name X3D writes, `CADInterchange`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Core => "Core",
            Self::Interchange => "Interchange",
            Self::CadInterchange => "CADInterchange",
            Self::Interactive => "Interactive",
            Self::Immersive => "Immersive",
            Self::Mpeg4Interactive => "MPEG4Interactive",
            Self::MedicalInterchange => "MedicalInterchange",
            Self::Full => "Full",
        }
    }

    /// The profile a name names, the inverse of [`X3dProfile::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|profile| profile.name() == name)
    }
}
