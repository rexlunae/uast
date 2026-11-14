use super::{Origin, Token};

/// A use of a constant macro kept as its name
/// ([`crate::Config::keep_constants`]): what the name stands for, fully
/// expanded, for where C needs the value (`#`, `##`) and for the
/// definition the unit is given.
#[derive(Debug)]
pub(crate) struct Kept {
    /// The macro's replacement, fully expanded; constant macros it names
    /// are kept tokens in turn.
    pub(crate) tokens: Vec<Token>,
    /// Where the macro's name was written in its `#define`.
    pub(crate) definition: Origin,
}
