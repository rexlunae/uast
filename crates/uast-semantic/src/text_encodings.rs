use crate::TextEncoding;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the text of a program is meant to be, as a whole and where a
/// function or one of its parameters differs ([`Claims::text`](crate::Claims::text)).
/// With nothing stated, all of it is [`TextEncoding::Utf8`].
///
/// It is asked for, not trusted: text is taken as UTF-8 only where
/// [`Program::infer_references`](crate::Program::infer_references) sees
/// every source of it and each is well-formed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEncodings {
    /// The encoding of text nothing below names.
    pub program: TextEncoding,
    /// The encoding of the text each function named takes, in place of
    /// the program's.
    pub functions: BTreeMap<String, TextEncoding>,
    /// The encoding of the text each parameter named takes, by function
    /// and then by parameter, in place of the function's and the
    /// program's.
    pub parameters: BTreeMap<String, BTreeMap<String, TextEncoding>>,
}

impl TextEncodings {
    /// The encoding asked of the text `parameter` of `function` takes.
    pub fn of(&self, function: &str, parameter: &str) -> TextEncoding {
        self.parameters
            .get(function)
            .and_then(|of| of.get(parameter))
            .or_else(|| self.functions.get(function))
            .copied()
            .unwrap_or(self.program)
    }
}
