//! One Modelica token.

use crate::modelica_token_kind::ModelicaTokenKind;

/// A token: its class and the bytes it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModelicaToken {
    pub(crate) kind: ModelicaTokenKind,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl ModelicaToken {
    /// The text it covers.
    pub(crate) fn text(self, source: &str) -> &str {
        &source[self.start..self.end]
    }
}
