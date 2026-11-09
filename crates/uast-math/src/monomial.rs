//! A product of variables to powers.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Variable;

/// A product of distinct variables, each to a positive power: `x²y`. The
/// empty product is `1`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Monomial {
    /// The variables and their powers, sorted by variable.
    factors: Vec<(Variable, u32)>,
}

impl Monomial {
    /// The empty product, `1`.
    pub fn one() -> Self {
        Self::default()
    }

    /// A variable to the first power.
    pub fn of(variable: Variable) -> Self {
        Self {
            factors: vec![(variable, 1)],
        }
    }

    /// The variables and their powers, sorted by variable.
    pub fn factors(&self) -> &[(Variable, u32)] {
        &self.factors
    }

    /// The sum of the powers.
    pub fn degree(&self) -> u32 {
        self.factors.iter().map(|(_, power)| power).sum()
    }

    /// The product of two monomials, or `None` when a power overflows.
    pub fn checked_mul(&self, other: &Self) -> Option<Self> {
        let mut factors = self.factors.clone();
        for (variable, power) in &other.factors {
            match factors.binary_search_by(|(known, _)| known.cmp(variable)) {
                Ok(index) => factors[index].1 = factors[index].1.checked_add(*power)?,
                Err(index) => factors.insert(index, (variable.clone(), *power)),
            }
        }
        Some(Self { factors })
    }
}

impl fmt::Display for Monomial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.factors.is_empty() {
            return f.write_str("1");
        }
        for (index, (variable, power)) in self.factors.iter().enumerate() {
            if index > 0 {
                f.write_str("*")?;
            }
            write!(f, "{variable}")?;
            if *power > 1 {
                write!(f, "^{power}")?;
            }
        }
        Ok(())
    }
}
