//! The conventions a reader of notation follows where notation alone does not decide.

use serde::{Deserialize, Serialize};

/// What the caller knows about a formula that its notation does not say.
///
/// The defaults are the common conventions: `f`, `g` and `h` name functions,
/// so `f(x)` is an application while `x(y+1)` is a product; an italic `i` is a
/// variable (an index far more often than `√−1` in running mathematics) and an
/// upright `i` or `ⅈ` the imaginary unit; `e` raised to a power is Euler's number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conventions {
    functions: Vec<String>,
    imaginary_unit: bool,
    eulers_number: bool,
}

impl Default for Conventions {
    fn default() -> Self {
        Self {
            functions: vec!["f".into(), "g".into(), "h".into()],
            imaginary_unit: false,
            eulers_number: true,
        }
    }
}

impl Conventions {
    /// Adds `name` to the identifiers that name functions.
    pub fn with_function(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        if !self.functions.contains(&name) {
            self.functions.push(name);
        }
        self
    }

    /// Removes `name` from the identifiers that name functions, for a text in
    /// which `f`, `g` or `h` is a variable.
    pub fn without_function(mut self, name: &str) -> Self {
        self.functions.retain(|function| function != name);
        self
    }

    /// Whether a free italic `i` is the imaginary unit.
    pub fn with_imaginary_unit(mut self, imaginary_unit: bool) -> Self {
        self.imaginary_unit = imaginary_unit;
        self
    }

    /// Whether `e` raised to a power is Euler's number.
    pub fn with_eulers_number(mut self, eulers_number: bool) -> Self {
        self.eulers_number = eulers_number;
        self
    }

    /// Whether `name` names a function.
    pub fn is_function(&self, name: &str) -> bool {
        self.functions.iter().any(|function| function == name)
    }

    /// Whether a free italic `i` is the imaginary unit.
    pub fn imaginary_unit(&self) -> bool {
        self.imaginary_unit
    }

    /// Whether `e` raised to a power is Euler's number.
    pub fn eulers_number(&self) -> bool {
        self.eulers_number
    }
}
