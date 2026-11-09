//! Units as written, and what they mean.

use super::dimension::superscript;
use super::unit_parser::UnitParser;
use super::{Dimension, Factor, UnitAtom, UnitError, UnitNotation, UnitTerm};
use crate::Rational;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// A unit of measure, as a product of [`UnitTerm`]s: `kg·m/s²` is the terms
/// `kg`, `m`, `s⁻²`.
///
/// The terms are what was written; the [`dimension`](Unit::dimension) and
/// [`factor`](Unit::factor) are derived from them rather than stored beside
/// them. Terms with a negative exponent are kept after the others, so a unit
/// reads back from its own display to an equal value; otherwise the written
/// order is kept, and `N·m` and `m·N` are different spellings of one meaning
/// ([`Unit::is_commensurable`] and [`Unit::factor_to`] compare meaning).
///
/// An affine temperature (°C, °F) alone is an absolute temperature and
/// converts with its offset. Inside a product, as in `J/(kg·°C)`, it can only
/// mean a temperature *difference*, which is how such units are read, so its
/// offset does not apply there.
///
/// A unit serializes as its print notation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Unit {
    terms: Vec<UnitTerm>,
}

impl Unit {
    /// The unit of a pure number.
    pub fn one() -> Self {
        Self::default()
    }

    /// A catalog atom alone.
    pub fn from_atom(atom: UnitAtom) -> Self {
        Self {
            terms: vec![UnitTerm::Atom {
                prefix: None,
                atom,
                exponent: 1,
            }],
        }
    }

    /// A unit from its terms. Terms with exponent zero are dropped.
    pub fn from_terms(terms: impl IntoIterator<Item = UnitTerm>) -> Self {
        let mut terms: Vec<UnitTerm> = terms
            .into_iter()
            .filter(|term| term.exponent() != 0)
            .collect();
        terms.sort_by_key(|term| term.exponent() < 0);
        Self { terms }
    }

    /// Reads a unit in the given notation.
    pub fn parse(text: &str, notation: UnitNotation) -> Result<Self, UnitError> {
        if text.trim() == "1" {
            return Ok(Self::one());
        }
        UnitParser::new(text, notation)
            .parse()
            .map(Self::from_terms)
    }

    /// Reads a UCUM expression.
    pub fn from_ucum(text: &str) -> Result<Self, UnitError> {
        Self::parse(text, UnitNotation::Ucum)
    }

    /// The terms, as written, with negative exponents last.
    pub fn terms(&self) -> &[UnitTerm] {
        &self.terms
    }

    /// Whether this is the unit of a pure number with no annotation.
    pub fn is_one(&self) -> bool {
        self.terms.is_empty()
    }

    /// The dimension, or an error if an exponent overflows.
    pub fn dimension(&self) -> Result<Dimension, UnitError> {
        let overflow = || UnitError::new(format!("the dimension of {self} overflows"));
        self.terms
            .iter()
            .try_fold(Dimension::NONE, |total, term| match term {
                UnitTerm::Atom { atom, exponent, .. } => atom
                    .dimension()
                    .checked_pow(*exponent)
                    .and_then(|power| total.checked_mul(power))
                    .ok_or_else(overflow),
                _ => Ok(total),
            })
    }

    /// The exact scale to the coherent SI unit of the dimension, or an error
    /// if it does not fit.
    pub fn factor(&self) -> Result<Factor, UnitError> {
        let overflow = || UnitError::new(format!("the factor of {self} overflows"));
        self.terms.iter().try_fold(Factor::ONE, |total, term| {
            let (base, exponent) = match term {
                UnitTerm::Atom {
                    prefix,
                    atom,
                    exponent,
                } => {
                    let base = match prefix {
                        Some(prefix) => prefix.factor().checked_mul(atom.factor()),
                        None => Some(atom.factor()),
                    };
                    (base.ok_or_else(overflow)?, *exponent)
                }
                UnitTerm::Number { value, exponent } => {
                    let value = Factor::from_rational(Rational::from_integer(i128::from(*value)))
                        .ok_or_else(overflow)?;
                    (value, *exponent)
                }
                UnitTerm::Annotation(_) => return Ok(total),
            };
            base.checked_pow(exponent)
                .and_then(|power| total.checked_mul(power))
                .ok_or_else(overflow)
        })
    }

    /// The offset an absolute temperature scale adds before scaling: present
    /// only when the unit is one affine atom to the first power.
    pub fn offset(&self) -> Option<Rational> {
        match self.terms.as_slice() {
            [
                UnitTerm::Atom {
                    prefix: None,
                    atom,
                    exponent: 1,
                },
            ] => atom.offset(),
            _ => None,
        }
    }

    /// Whether the two units measure the same dimension, angle included.
    pub fn is_commensurable(&self, other: &Self) -> bool {
        matches!((self.dimension(), other.dimension()), (Ok(a), Ok(b)) if a == b)
    }

    /// The exact factor that turns a value in this unit into one in `other`.
    ///
    /// Refused when the dimensions differ, and when either unit is an
    /// absolute temperature scale with an offset, where no factor alone
    /// converts; use [`Unit::convert`] for those.
    pub fn factor_to(&self, other: &Self) -> Result<Factor, UnitError> {
        self.check_commensurable(other)?;
        if self.offset().is_some() || other.offset().is_some() {
            return Err(UnitError::new(format!(
                "{self} to {other} is affine, so no factor converts it"
            )));
        }
        self.factor()?
            .checked_div(other.factor()?)
            .ok_or_else(|| UnitError::new(format!("{self} to {other} overflows")))
    }

    /// Converts an exact value from this unit to `other`, applying offsets.
    /// The answer is exact when neither factor involves π; otherwise it is an
    /// error, and [`Unit::convert_f64`] gives the floating value.
    pub fn convert(&self, value: Rational, other: &Self) -> Result<Rational, UnitError> {
        self.check_commensurable(other)?;
        let overflow = || UnitError::new(format!("converting {self} to {other} overflows"));
        let ratio = self
            .factor()?
            .checked_div(other.factor()?)
            .ok_or_else(overflow)?
            .to_rational()
            .ok_or_else(|| {
                UnitError::new(format!(
                    "{self} to {other} is not a rational factor; convert in floating point"
                ))
            })?;
        let zero = Rational::ZERO;
        let shifted = value
            .checked_add(self.offset().unwrap_or(zero))
            .ok_or_else(overflow)?;
        let other_offset = other.offset().unwrap_or(zero);
        // (v + o1) × f1 = (w + o2) × f2, so w = (v + o1) × f1/f2 − o2.
        shifted
            .checked_mul(ratio)
            .and_then(|scaled| scaled.checked_sub(other_offset))
            .ok_or_else(overflow)
    }

    /// Converts a floating value from this unit to `other`, applying offsets.
    pub fn convert_f64(&self, value: f64, other: &Self) -> Result<f64, UnitError> {
        self.check_commensurable(other)?;
        let si = (value + self.offset().map_or(0.0, Rational::to_f64)) * self.factor()?.to_f64();
        Ok(si / other.factor()?.to_f64() - other.offset().map_or(0.0, Rational::to_f64))
    }

    fn check_commensurable(&self, other: &Self) -> Result<(), UnitError> {
        let (left, right) = (self.dimension()?, other.dimension()?);
        if left == right {
            Ok(())
        } else {
            Err(UnitError::new(format!(
                "{self} ({left}) and {other} ({right}) measure different dimensions"
            )))
        }
    }

    /// The UCUM form, or an error for an atom UCUM does not define (the
    /// torr) or a number UCUM cannot raise to a power.
    pub fn to_ucum(&self) -> Result<String, UnitError> {
        let mut text = String::new();
        for term in &self.terms {
            let exponent = term.exponent();
            let magnitude = exponent.unsigned_abs();
            let piece = match term {
                UnitTerm::Atom { prefix, atom, .. } => {
                    let code = atom.ucum().ok_or_else(|| {
                        UnitError::new(format!("{} has no UCUM code", atom.name()))
                    })?;
                    let prefix = prefix.map_or("", |prefix| prefix.ucum());
                    let power = if magnitude == 1 {
                        String::new()
                    } else {
                        magnitude.to_string()
                    };
                    format!("{prefix}{code}{power}")
                }
                UnitTerm::Number { value: 10, .. } => format!("10*{magnitude}"),
                UnitTerm::Number { value, .. } if magnitude == 1 => value.to_string(),
                UnitTerm::Number { value, .. } => {
                    return Err(UnitError::new(format!(
                        "UCUM cannot write {value} to the power {exponent}"
                    )));
                }
                UnitTerm::Annotation(text) => format!("{{{text}}}"),
            };
            if exponent < 0 {
                text.push('/');
            } else if !text.is_empty() && !matches!(term, UnitTerm::Annotation(_)) {
                text.push('.');
            }
            text.push_str(&piece);
        }
        if text.is_empty() {
            text.push('1');
        }
        Ok(text)
    }
}

fn print_term(term: &UnitTerm, exponent: i32) -> String {
    let power = if exponent == 1 {
        String::new()
    } else {
        superscript(exponent)
    };
    match term {
        UnitTerm::Atom { prefix, atom, .. } => {
            let prefix = prefix.map_or("", |prefix| prefix.symbol());
            format!("{prefix}{}{power}", atom.symbol())
        }
        UnitTerm::Number { value, .. } => format!("{value}{power}"),
        UnitTerm::Annotation(text) => format!("{{{text}}}"),
    }
}

impl fmt::Display for Unit {
    /// Writes print notation: `kg·m/s²`, `J/(kg·K)`, `s⁻¹`, and `1` for a pure
    /// number.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let positive: Vec<String> = self
            .terms
            .iter()
            .filter(|term| term.exponent() > 0)
            .map(|term| print_term(term, i32::from(term.exponent())))
            .collect();
        let negative: Vec<&UnitTerm> = self
            .terms
            .iter()
            .filter(|term| term.exponent() < 0)
            .collect();
        if positive.is_empty() {
            if negative.is_empty() {
                return f.write_str("1");
            }
            let all: Vec<String> = negative
                .iter()
                .map(|term| print_term(term, i32::from(term.exponent())))
                .collect();
            return f.write_str(&all.join("·"));
        }
        f.write_str(&positive.join("·"))?;
        if negative.is_empty() {
            return Ok(());
        }
        let denominator: Vec<String> = negative
            .iter()
            .map(|term| print_term(term, -i32::from(term.exponent())))
            .collect();
        if denominator.len() == 1 {
            write!(f, "/{}", denominator[0])
        } else {
            write!(f, "/({})", denominator.join("·"))
        }
    }
}

impl FromStr for Unit {
    type Err = UnitError;
    /// Reads print notation (which also accepts UCUM codes as symbols).
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text, UnitNotation::Print)
    }
}

impl TryFrom<String> for Unit {
    type Error = UnitError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Unit> for String {
    fn from(value: Unit) -> Self {
        value.to_string()
    }
}

impl From<UnitAtom> for Unit {
    fn from(atom: UnitAtom) -> Self {
        Self::from_atom(atom)
    }
}
