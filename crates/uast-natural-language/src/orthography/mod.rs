use serde::{Deserialize, Serialize};

/// How a language writes one word beside the next.
///
/// A realizer that always put a space between words was writing the
/// Latin-alphabet convention into every language. Japanese, Chinese and Thai
/// write words side by side with nothing between them, so the convention is
/// data a profile states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Spacing {
    /// Words are written apart: *the house*.
    Space,
    /// Words are written together: 富士山は.
    None,
}

#[allow(clippy::module_inception)]
mod orthography;
#[cfg(test)]
mod tests;

pub use orthography::Orthography;
