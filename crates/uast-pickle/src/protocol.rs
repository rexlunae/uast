use serde::{Deserialize, Serialize};

use crate::PickleError;

/// A pickle protocol, 0 to 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Protocol(u8);

impl Protocol {
    /// The highest protocol there is.
    pub const HIGHEST: Self = Self(5);
    /// The protocol CPython 3.8 to 3.13 writes when none is asked for.
    pub const DEFAULT: Self = Self(4);

    /// The protocol numbered `number`.
    pub fn new(number: i64) -> Result<Self, PickleError> {
        match u8::try_from(number) {
            Ok(n) if n <= Self::HIGHEST.0 => Ok(Self(n)),
            _ => Err(PickleError::Protocol { number }),
        }
    }

    /// Its number.
    pub const fn number(self) -> u8 {
        self.0
    }
}

impl std::fmt::Display for Protocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "protocol {}", self.0)
    }
}
