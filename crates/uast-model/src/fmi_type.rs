//! The type of an FMI variable.

use serde::{Deserialize, Serialize};

/// The type of an FMI variable: the element FMI 3.0 declares it with, or the
/// type child of an FMI 2.0 `ScalarVariable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FmiType {
    /// FMI 2.0's `Real`, a double.
    Real,
    /// FMI 2.0's `Integer`, a 32-bit signed integer.
    Integer,
    Float32,
    Float64,
    Int8,
    UInt8,
    Int16,
    UInt16,
    Int32,
    UInt32,
    Int64,
    UInt64,
    Boolean,
    String,
    Binary,
    Enumeration,
    Clock,
}

impl FmiType {
    /// Every type.
    pub const ALL: [Self; 17] = [
        Self::Real,
        Self::Integer,
        Self::Float32,
        Self::Float64,
        Self::Int8,
        Self::UInt8,
        Self::Int16,
        Self::UInt16,
        Self::Int32,
        Self::UInt32,
        Self::Int64,
        Self::UInt64,
        Self::Boolean,
        Self::String,
        Self::Binary,
        Self::Enumeration,
        Self::Clock,
    ];

    /// The element name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Real => "Real",
            Self::Integer => "Integer",
            Self::Float32 => "Float32",
            Self::Float64 => "Float64",
            Self::Int8 => "Int8",
            Self::UInt8 => "UInt8",
            Self::Int16 => "Int16",
            Self::UInt16 => "UInt16",
            Self::Int32 => "Int32",
            Self::UInt32 => "UInt32",
            Self::Int64 => "Int64",
            Self::UInt64 => "UInt64",
            Self::Boolean => "Boolean",
            Self::String => "String",
            Self::Binary => "Binary",
            Self::Enumeration => "Enumeration",
            Self::Clock => "Clock",
        }
    }

    /// The type an element name names in `version`'s vocabulary.
    pub fn from_name(name: &str, version: crate::FmiVersion) -> Option<Self> {
        let kind = Self::ALL.into_iter().find(|kind| kind.name() == name)?;
        let v2 = matches!(
            kind,
            Self::Real | Self::Integer | Self::Boolean | Self::String | Self::Enumeration
        );
        let v3 = !matches!(kind, Self::Real | Self::Integer);
        match version {
            crate::FmiVersion::V2 => v2.then_some(kind),
            crate::FmiVersion::V3 => v3.then_some(kind),
        }
    }

    /// The type a type definition element names: FMI 3.0's `Float64Type`.
    pub fn from_definition(name: &str) -> Option<Self> {
        Self::from_name(name.strip_suffix("Type")?, crate::FmiVersion::V3)
    }

    /// Whether a variable of this type may be continuous.
    pub const fn is_float(self) -> bool {
        matches!(self, Self::Real | Self::Float32 | Self::Float64)
    }

    /// Whether a variable of this type may carry a `unit`.
    pub const fn has_unit(self) -> bool {
        self.is_float()
            || matches!(
                self,
                Self::Integer
                    | Self::Int8
                    | Self::UInt8
                    | Self::Int16
                    | Self::UInt16
                    | Self::Int32
                    | Self::UInt32
                    | Self::Int64
                    | Self::UInt64
            )
    }
}
