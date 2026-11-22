use crate::FallbackReason;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A pointer [`Program::infer_references`](crate::Program::infer_references)
/// left as an address, and why; or, with the reason
/// [`Encoding`](crate::FallbackReason::Encoding), a reference to text it
/// left as bytes; or, with the reason
/// [`Unnumbered`](crate::FallbackReason::Unnumbered) or
/// [`Exposed`](crate::FallbackReason::Exposed), a value for which it
/// left the program's interfaces written out as functions.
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
        // What fell back for its encoding is a reference still, to bytes.
        let stays = match self.reason {
            FallbackReason::Encoding => "a reference to bytes that end at a zero",
            FallbackReason::Unnumbered | FallbackReason::Exposed => {
                "a value found by the number it holds"
            }
            _ => "an address",
        };
        write!(
            f,
            "`{}` in `{}` stays {stays}: {}",
            self.name, self.function, self.reason
        )
    }
}
