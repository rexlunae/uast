//! Which linear notation a formula is written in.

use crate::{AsciiMathReader, UnicodeMathReader};

/// Which linear notation a formula is written in, for the places where the
/// two the shared parser reads differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinearNotation {
    /// UnicodeMath (Unicode Technical Note 28) and plain Unicode text.
    UnicodeMath,
    /// AsciiMath.
    AsciiMath,
}

impl LinearNotation {
    /// The wire form of the language a formula in this notation names at its root.
    pub(crate) const fn language(self) -> &'static str {
        match self {
            Self::UnicodeMath => UnicodeMathReader::LANGUAGE,
            Self::AsciiMath => AsciiMathReader::LANGUAGE,
        }
    }

    /// Whether `[[a,b],[c,d]]` is a matrix, as AsciiMath has it.
    pub(crate) fn matrices(self) -> bool {
        self == Self::AsciiMath
    }

    /// Whether an operand of `/` is the whole run of operands beside it, as
    /// UnicodeMath has it (`dy/dx` is `dy` over `dx`), rather than one simple
    /// expression, as AsciiMath has it (`2x/3y` is `2 (x/3) y`).
    pub(crate) fn runs(self) -> bool {
        self == Self::UnicodeMath
    }
}
