//! Physical quantities.

use super::{Unit, UnitError, UnitNotation};
use crate::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// A value with a unit, and optionally its standard uncertainty in the same
/// unit: `9.81 m/s²`, `1.674(2) kg`, `20 ± 0.5 °C`.
///
/// The value is the numeral as stated, so its precision survives.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Quantity {
    value: Decimal,
    unit: Unit,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    uncertainty: Option<Decimal>,
}

impl Quantity {
    /// A value in a unit.
    pub fn new(value: Decimal, unit: Unit) -> Self {
        Self {
            value,
            unit,
            uncertainty: None,
        }
    }

    /// The same quantity with a standard uncertainty, in its unit.
    pub fn with_uncertainty(mut self, uncertainty: Decimal) -> Self {
        self.uncertainty = Some(uncertainty);
        self
    }

    /// The numeral.
    pub fn value(&self) -> Decimal {
        self.value
    }

    /// The unit.
    pub fn unit(&self) -> &Unit {
        &self.unit
    }

    /// The standard uncertainty, if stated.
    pub fn uncertainty(&self) -> Option<Decimal> {
        self.uncertainty
    }

    /// The value expressed in another unit of the same dimension, in floating
    /// point.
    pub fn value_in(&self, unit: &Unit) -> Result<f64, UnitError> {
        self.unit.convert_f64(self.value.to_f64(), unit)
    }

    /// Reads a quantity whose unit is in the given notation.
    ///
    /// The value is a decimal numeral; an uncertainty follows it either in
    /// concise form, digits in parentheses that apply to the last digits
    /// (`1.674(2)`), or after `±` or `+/-`. A bare numeral is a pure number.
    pub fn parse(text: &str, notation: UnitNotation) -> Result<Self, UnitError> {
        let text = text.trim();
        let numeral_end = text
            .char_indices()
            .find(|&(index, character)| {
                !(character.is_ascii_digit()
                    || matches!(character, '.' | '-' | '+')
                    || (matches!(character, 'e' | 'E')
                        && text[index + 1..].chars().next().is_some_and(|next| {
                            next.is_ascii_digit() || next == '-' || next == '+'
                        })))
            })
            .map_or(text.len(), |(index, _)| index);
        let mut value: Decimal = text[..numeral_end]
            .parse()
            .map_err(|error| UnitError::new(format!("{error}")))?;
        let mut rest = &text[numeral_end..];
        let mut uncertainty = None;
        if let Some(inner) = rest.strip_prefix('(') {
            let (digits, after) = inner
                .split_once(')')
                .ok_or_else(|| UnitError::new(format!("{text:?}: unterminated uncertainty")))?;
            let digits: i128 = digits.parse().map_err(|_| {
                UnitError::new(format!("{text:?}: {digits:?} is not an uncertainty"))
            })?;
            rest = after;
            // `1.67262192(5)e-27`: a power of ten after the parentheses scales both.
            let mut scale = 0;
            if let Some(power) = rest.strip_prefix(['e', 'E']) {
                let end = power
                    .char_indices()
                    .find(|&(index, character)| {
                        !(character.is_ascii_digit()
                            || (index == 0 && matches!(character, '-' | '+')))
                    })
                    .map_or(power.len(), |(index, _)| index);
                scale = power[..end]
                    .parse::<i32>()
                    .map_err(|_| UnitError::new(format!("{text:?}: bad exponent")))?;
                rest = &power[end..];
            }
            let exponent = value
                .exponent()
                .checked_add(scale)
                .ok_or_else(|| UnitError::new(format!("{text:?}: exponent out of range")))?;
            value = Decimal::new(value.significand(), exponent);
            uncertainty = Some(Decimal::new(digits, exponent));
        }
        let trimmed = rest.trim_start();
        let marker = ["±", "+/-", "+-"]
            .into_iter()
            .find(|marker| trimmed.starts_with(marker));
        if let Some(marker) = marker {
            if uncertainty.is_some() {
                return Err(UnitError::new(format!("{text:?} states two uncertainties")));
            }
            let after = trimmed[marker.len()..].trim_start();
            let end = after
                .find(|character: char| {
                    !(character.is_ascii_digit()
                        || matches!(character, '.' | 'e' | 'E' | '-' | '+'))
                })
                .unwrap_or(after.len());
            uncertainty = Some(
                after[..end]
                    .parse()
                    .map_err(|error| UnitError::new(format!("{error}")))?,
            );
            rest = &after[end..];
        }
        let rest = rest.trim();
        let unit = if rest.is_empty() {
            Unit::one()
        } else {
            Unit::parse(rest, notation)?
        };
        Ok(Self {
            value,
            unit,
            uncertainty,
        })
    }
}

impl fmt::Display for Quantity {
    /// Writes `9.81 m/s²` or `20 ± 0.5 °C`; a pure number has no unit.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value)?;
        if let Some(uncertainty) = self.uncertainty {
            write!(f, " ± {uncertainty}")?;
        }
        if !self.unit.is_one() {
            write!(f, " {}", self.unit)?;
        }
        Ok(())
    }
}

impl FromStr for Quantity {
    type Err = UnitError;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text, UnitNotation::Print)
    }
}
