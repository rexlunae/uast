//! Physical dimensions.

use super::BaseDimension;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A physical dimension: an integer power of each [`BaseDimension`].
///
/// Force is `L M T⁻²`; a pure number is all zeros. Two quantities can be
/// added, compared or converted between exactly when their dimensions are
/// equal. Exponents are integers because UCUM and FMI write them so; a
/// product that leaves the `i8` range is reported, never wrapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Dimension {
    exponents: [i8; 8],
}

impl Dimension {
    /// The dimension of a pure number.
    pub const NONE: Self = Self { exponents: [0; 8] };

    /// A dimension from its exponents, in [`BaseDimension::ALL`] order:
    /// length, mass, time, current, temperature, amount, luminous intensity,
    /// angle.
    pub const fn new(exponents: [i8; 8]) -> Self {
        Self { exponents }
    }

    /// One base dimension to the first power.
    pub const fn base(base: BaseDimension) -> Self {
        let mut exponents = [0; 8];
        exponents[base.index()] = 1;
        Self { exponents }
    }

    /// The exponent of one base dimension.
    pub const fn exponent(self, base: BaseDimension) -> i8 {
        self.exponents[base.index()]
    }

    /// All eight exponents, in [`BaseDimension::ALL`] order.
    pub const fn exponents(self) -> [i8; 8] {
        self.exponents
    }

    /// Whether this is a pure number in the SI's sense, where angle does not
    /// count: the radian and the steradian are dimensionless.
    pub const fn is_dimensionless(self) -> bool {
        let mut index = 0;
        while index < 7 {
            if self.exponents[index] != 0 {
                return false;
            }
            index += 1;
        }
        true
    }

    /// The same dimension with angle removed, for comparing in the SI's sense.
    pub const fn without_angle(self) -> Self {
        let mut exponents = self.exponents;
        exponents[BaseDimension::PlaneAngle.index()] = 0;
        Self { exponents }
    }

    /// The dimension of a product, or `None` if an exponent overflows.
    pub const fn checked_mul(self, other: Self) -> Option<Self> {
        let mut exponents = [0; 8];
        let mut index = 0;
        while index < 8 {
            exponents[index] = match self.exponents[index].checked_add(other.exponents[index]) {
                Some(value) => value,
                None => return None,
            };
            index += 1;
        }
        Some(Self { exponents })
    }

    /// The dimension of a quotient, or `None` if an exponent overflows.
    pub const fn checked_div(self, other: Self) -> Option<Self> {
        match other.checked_pow(-1) {
            Some(reciprocal) => self.checked_mul(reciprocal),
            None => None,
        }
    }

    /// The dimension of a power, or `None` if an exponent overflows.
    pub const fn checked_pow(self, power: i8) -> Option<Self> {
        let mut exponents = [0; 8];
        let mut index = 0;
        while index < 8 {
            exponents[index] = match self.exponents[index].checked_mul(power) {
                Some(value) => value,
                None => return None,
            };
            index += 1;
        }
        Some(Self { exponents })
    }
}

impl fmt::Display for Dimension {
    /// Writes the nonzero powers as `L M T⁻²`, and `1` for a pure number.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for base in BaseDimension::ALL {
            let exponent = self.exponent(base);
            if exponent == 0 {
                continue;
            }
            if !first {
                f.write_str(" ")?;
            }
            first = false;
            f.write_str(base.symbol())?;
            if exponent != 1 {
                f.write_str(&superscript(i32::from(exponent)))?;
            }
        }
        if first {
            f.write_str("1")?;
        }
        Ok(())
    }
}

/// An integer in Unicode superscript digits, `⁻²`.
pub(crate) fn superscript(value: i32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut text = String::new();
    if value < 0 {
        text.push('⁻');
    }
    for digit in value.unsigned_abs().to_string().bytes() {
        text.push(DIGITS[usize::from(digit - b'0')]);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{BaseDimension, Dimension};

    const FORCE: Dimension = Dimension::new([1, 1, -2, 0, 0, 0, 0, 0]);

    #[test]
    fn products_add_exponents() {
        let length = Dimension::base(BaseDimension::Length);
        let acceleration = length
            .checked_div(Dimension::base(BaseDimension::Time).checked_pow(2).unwrap())
            .unwrap();
        let force = Dimension::base(BaseDimension::Mass)
            .checked_mul(acceleration)
            .unwrap();
        assert_eq!(force, FORCE);
        assert_eq!(force.to_string(), "L M T⁻²");
        assert_eq!(Dimension::NONE.to_string(), "1");
        assert_eq!(
            Dimension::new([127, 0, 0, 0, 0, 0, 0, 0]).checked_pow(2),
            None
        );
    }

    #[test]
    fn angle_is_tracked_but_dimensionless_in_the_si_sense() {
        let angle = Dimension::base(BaseDimension::PlaneAngle);
        assert_ne!(angle, Dimension::NONE);
        assert!(angle.is_dimensionless());
        assert_eq!(angle.without_angle(), Dimension::NONE);
        assert!(!FORCE.is_dimensionless());
    }
}
