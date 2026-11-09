//! The schemas a STEP file is commonly written in.

use serde::{Deserialize, Serialize};

/// A schema named in `FILE_SCHEMA` that this reader knows by name: the
/// application protocols for mechanical design, and the IFC releases for
/// buildings. The schema is the version of the file's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StepSchema {
    /// AP203, configuration-controlled 3D design (`CONFIG_CONTROL_DESIGN`).
    Ap203,
    /// AP209, multidisciplinary analysis and design (`STRUCTURAL_ANALYSIS_DESIGN`).
    Ap209,
    /// AP214, automotive design (`AUTOMOTIVE_DESIGN`).
    Ap214,
    /// AP242, managed model-based 3D engineering.
    Ap242,
    /// IFC 2x3.
    Ifc2x3,
    /// IFC 4.
    Ifc4,
    /// IFC 4.3.
    Ifc4x3,
}

impl StepSchema {
    /// Every known schema.
    pub const ALL: [Self; 7] = [
        Self::Ap203,
        Self::Ap209,
        Self::Ap214,
        Self::Ap242,
        Self::Ifc2x3,
        Self::Ifc4,
        Self::Ifc4x3,
    ];

    /// The version this schema gives the `step` language, as in `code:step@ap214`.
    pub const fn version(self) -> &'static str {
        match self {
            Self::Ap203 => "ap203",
            Self::Ap209 => "ap209",
            Self::Ap214 => "ap214",
            Self::Ap242 => "ap242",
            Self::Ifc2x3 => "ifc2x3",
            Self::Ifc4 => "ifc4",
            Self::Ifc4x3 => "ifc4x3",
        }
    }

    /// The schema a `FILE_SCHEMA` entry names, ignoring case and any object
    /// identifier after the name, as in `'AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'`.
    pub fn from_schema_name(name: &str) -> Option<Self> {
        let name = name
            .split(|c: char| c.is_whitespace() || c == '{')
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        Some(match name.as_str() {
            "CONFIG_CONTROL_DESIGN" => Self::Ap203,
            "STRUCTURAL_ANALYSIS_DESIGN" => Self::Ap209,
            "IFC2X3" => Self::Ifc2x3,
            "IFC4" => Self::Ifc4,
            _ if name.starts_with("AP203") => Self::Ap203,
            _ if name.starts_with("AP209") => Self::Ap209,
            // AP214's conformance classes are schemas of their own, as in
            // `AUTOMOTIVE_DESIGN_CC2`.
            _ if name.starts_with("AP214") || name.starts_with("AUTOMOTIVE_DESIGN") => Self::Ap214,
            _ if name.starts_with("AP242") => Self::Ap242,
            _ if name.starts_with("IFC4X3") => Self::Ifc4x3,
            _ => return None,
        })
    }
}
