use super::{Prefix, UnitAtom};
use serde::{Deserialize, Serialize};

/// One factor of a [`Unit`](super::Unit) as written.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitTerm {
    /// A catalog unit, perhaps prefixed, to an integer power: `km²`, `s⁻¹`.
    Atom {
        prefix: Option<Prefix>,
        atom: UnitAtom,
        exponent: i8,
    },
    /// A pure number to an integer power: UCUM's `10*3`, or `1000` in `1000 L`.
    Number { value: u64, exponent: i8 },
    /// A UCUM annotation, `{cells}`: text that qualifies the unit and is
    /// dimensionless one. It is open text, so it stays a string.
    Annotation(String),
}

impl UnitTerm {
    /// The power this term is raised to; an annotation's is one.
    pub fn exponent(&self) -> i8 {
        match self {
            Self::Atom { exponent, .. } | Self::Number { exponent, .. } => *exponent,
            Self::Annotation(_) => 1,
        }
    }

    pub(crate) fn with_exponent(self, exponent: i8) -> Self {
        match self {
            Self::Atom { prefix, atom, .. } => Self::Atom {
                prefix,
                atom,
                exponent,
            },
            Self::Number { value, .. } => Self::Number { value, exponent },
            annotation @ Self::Annotation(_) => annotation,
        }
    }
}
