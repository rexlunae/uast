use crate::FallbackReason;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A pointer [`Program::infer_references`](crate::Program::infer_references)
/// left as an address, and why; or, with the reason
/// [`Encoding`](crate::FallbackReason::Encoding), a reference to text it
/// left as bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fallback {
    /// The function it is a parameter or variable of, or the record it is
    /// a field of.
    pub function: String,
    /// Its name there.
    pub name: String,
    pub reason: FallbackReason,
}

impl fmt::Display for Fallback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` in `{}` stays an address: {}",
            self.name, self.function, self.reason
        )
    }
}
