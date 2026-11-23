use crate::FallbackReason;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A pointer [`Program::infer_references`](crate::Program::infer_references)
/// left as an address, and why; or, with the reason
/// [`Encoding`](crate::FallbackReason::Encoding), a reference to text it
/// left as bytes; or, with the reason
/// [`Unnumbered`](crate::FallbackReason::Unnumbered),
/// [`Exposed`](crate::FallbackReason::Exposed) or
/// [`Renumbered`](crate::FallbackReason::Renumbered), a value for which
/// it left the interface of that value's record written out as
/// functions; with the reason
/// [`InterfaceUnchecked`](crate::FallbackReason::InterfaceUnchecked)
/// or [`InterfaceReached`](crate::FallbackReason::InterfaceReached),
/// an interface it left so; with
/// [`OwnerUnchecked`](crate::FallbackReason::OwnerUnchecked), a field it
/// left an address; or, with
/// [`Unchecked`](crate::FallbackReason::Unchecked) and no name, that it
/// changed nothing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fallback {
    /// The function it is a parameter or variable of, or the record it is
    /// a field of; empty for what is no part of either.
    pub function: String,
    /// Its name there; the name of an interface left written out, with
    /// the reason
    /// [`InterfaceUnchecked`](crate::FallbackReason::InterfaceUnchecked)
    /// or [`InterfaceReached`](crate::FallbackReason::InterfaceReached).
    pub name: String,
    pub reason: FallbackReason,
}

impl fmt::Display for Fallback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // What fell back for its encoding is a reference still, to bytes.
        let stays = match self.reason {
            FallbackReason::Encoding => "a reference to bytes that end at a zero",
            FallbackReason::Unnumbered | FallbackReason::Exposed | FallbackReason::Renumbered => {
                "a value found by the number it holds"
            }
            FallbackReason::InterfaceUnchecked | FallbackReason::InterfaceReached => {
                return write!(
                    f,
                    "`{}` stays written out as the functions that find a record by its number: {}",
                    self.name, self.reason
                );
            }
            FallbackReason::Unchecked if self.name.is_empty() && self.function.is_empty() => {
                return write!(f, "nothing is changed: {}", self.reason);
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
