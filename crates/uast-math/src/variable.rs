//! A variable of a formula's meaning.

use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::MathVariant;

/// A variable: a name, and the style it is written in when the style tells
/// variables apart (`x` and `𝐱` are different variables).
///
/// A numeric subscript is part of the name (`x_1`), because `x₁` and `x₂` are
/// two variables; a subscript that is itself a variable indexes instead
/// (`aₙ` is `index(a, n)`), so a binder over `n` reaches it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Variable {
    name: String,
    variant: Option<MathVariant>,
}

impl Variable {
    /// A variable named `name` in the default style.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            variant: None,
        }
    }

    /// A variable named `name` written in `variant`.
    pub fn styled(name: impl Into<String>, variant: Option<MathVariant>) -> Self {
        Self {
            name: name.into(),
            variant,
        }
    }

    /// The name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The style, when it is part of the variable's identity.
    pub fn variant(&self) -> Option<MathVariant> {
        self.variant
    }
}

impl fmt::Display for Variable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.variant {
            Some(variant) => match variant.style(self.name.chars().next().unwrap_or(' ')) {
                Some(styled) if self.name.chars().count() == 1 => write!(f, "{styled}"),
                _ => write!(f, "{}:{}", self.name, variant),
            },
            None => f.write_str(&self.name),
        }
    }
}
