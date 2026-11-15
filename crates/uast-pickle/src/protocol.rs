use serde::{Deserialize, Serialize};

use crate::PickleError;

/// A pickle protocol, 0 to 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "i64", into = "u8")]
pub struct Protocol(u8);

impl TryFrom<i64> for Protocol {
    type Error = PickleError;

    fn try_from(number: i64) -> Result<Self, PickleError> {
        Self::new(number)
    }
}

impl From<Protocol> for u8 {
    fn from(protocol: Protocol) -> u8 {
        protocol.0
    }
}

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

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde::de::IntoDeserializer;
    use serde::de::value::{Error, I64Deserializer};

    use super::Protocol;

    #[test]
    fn a_protocol_past_5_is_not_deserialized() {
        let five: I64Deserializer<Error> = 5i64.into_deserializer();
        assert_eq!(Protocol::deserialize(five).ok(), Some(Protocol::HIGHEST));
        let six: I64Deserializer<Error> = 6i64.into_deserializer();
        assert!(Protocol::deserialize(six).is_err());
    }
}
