/// How a language writes one word beside the next.
///
/// A realizer that always put a space between words was writing the
/// Latin-alphabet convention into every language. Japanese, Chinese and Thai
/// write words side by side with nothing between them, so the convention is
/// data a profile states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spacing {
    /// Words are written apart: *the house*.
    Space,
    /// Words are written together: 富士山は.
    None,
}

/// How each word of a sentence is written: set apart or run together, and
/// whether its first letter is capitalized.
///
/// Casing is a property of the script as well as of the language. A script
/// without case has nothing to capitalize -- 富士山 has no capital -- and a
/// language that normally capitalizes may nonetheless write a word lower case
/// on purpose, which the realizer should not undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Orthography {
    pub spacing: Spacing,
    /// Whether the script distinguishes letter case, so a sentence may open
    /// with a capital.
    pub cased: bool,
}

impl Default for Orthography {
    /// The convention the profiles that predate it had: words apart, a capital
    /// to open the sentence.
    fn default() -> Self {
        Self::spaced()
    }
}

impl Orthography {
    /// Words set apart, a sentence opened with a capital.
    pub fn spaced() -> Self {
        Self {
            spacing: Spacing::Space,
            cased: true,
        }
    }

    /// Words run together, no letter case.
    pub fn unspaced() -> Self {
        Self {
            spacing: Spacing::None,
            cased: false,
        }
    }

    /// Whether a space is written between two words.
    pub fn separates(&self) -> bool {
        self.spacing == Spacing::Space
    }
}

#[cfg(test)]
mod tests {
    use super::{Orthography, Spacing};

    #[test]
    fn spacing_is_a_policy_and_the_default_is_the_spaced_one() {
        assert!(Orthography::default().separates());
        assert!(!Orthography::unspaced().separates());
        assert_eq!(Orthography::spaced().spacing, Spacing::Space);
    }
}
