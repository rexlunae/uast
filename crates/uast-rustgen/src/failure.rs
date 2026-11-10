//! Error plumbing for the lowerings: a `Result` over [`Error`], `bail!` and
//! `ensure!` for messages without a source location, and `context` on
//! options that a well-formed input always fills.
use crate::Error;

pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Returns `Error::Lowering` with a formatted message.
#[macro_export]
#[doc(hidden)]
macro_rules! bail {
    ($($arg:tt)*) => {
        return Err($crate::Error::Lowering(format!($($arg)*)))
    };
}

/// Returns `Error::Lowering` unless the condition holds.
#[macro_export]
#[doc(hidden)]
macro_rules! ensure {
    ($condition:expr, $($arg:tt)*) => {
        if !$condition {
            $crate::bail!($($arg)*);
        }
    };
}

/// Turns a missing value into an error naming what was missing.
pub(crate) trait Context<T> {
    fn context(self, what: &str) -> Result<T>;
    fn with_context(self, what: impl FnOnce() -> String) -> Result<T>;
}

impl<T> Context<T> for Option<T> {
    fn context(self, what: &str) -> Result<T> {
        self.ok_or_else(|| Error::Malformed(format!("missing {what}")))
    }
    fn with_context(self, what: impl FnOnce() -> String) -> Result<T> {
        self.ok_or_else(|| Error::Malformed(what()))
    }
}
