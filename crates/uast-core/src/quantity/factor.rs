//! Exact conversion factors.

use super::dimension::superscript;
use crate::{Decimal, Rational};
use serde::{Deserialize, Serialize};
use std::fmt;

/// An exact positive or negative scale: `ratio × 10^power_of_ten × π^power_of_pi`.
///
/// Every unit in the catalog is an exact multiple of the coherent SI unit of
/// its dimension once π is allowed: the inch is `0.0254` m by definition, the
/// US survey foot `1200/3937` m, the degree `π/180` rad, the parsec
/// `648000/π` au. Holding the factor this way keeps conversion exact and keeps
/// `Eq`; [`Factor::to_f64`] gives the floating value when that is wanted.
///
/// The form is canonical — the ratio's denominator shares no factor with ten
/// and its numerator has no trailing zero — so equal factors are equal values.
/// Arithmetic answers `None` rather than rounding when a result does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Factor {
    ratio: Rational,
    power_of_ten: i32,
    power_of_pi: i8,
}

impl Factor {
    /// The identity scale.
    pub const ONE: Self = Self {
        ratio: Rational::ONE,
        power_of_ten: 0,
        power_of_pi: 0,
    };

    /// `ratio × 10^power_of_ten × π^power_of_pi`, in canonical form, or `None`
    /// when the canonical ratio does not fit an `i128` fraction.
    pub const fn new(ratio: Rational, power_of_ten: i32, power_of_pi: i8) -> Option<Self> {
        if ratio.is_zero() {
            return Some(Self {
                ratio: Rational::ZERO,
                power_of_ten: 0,
                power_of_pi: 0,
            });
        }
        let mut numerator = ratio.numerator();
        let mut denominator = ratio.denominator();
        let mut power_of_ten = power_of_ten;
        // Write the denominator as 2^twos × 5^fives × rest, then scale the
        // fraction so the denominator's 2s and 5s become a power of ten.
        let mut twos = 0;
        while denominator % 2 == 0 {
            denominator /= 2;
            twos += 1;
        }
        let mut fives = 0;
        while denominator % 5 == 0 {
            denominator /= 5;
            fives += 1;
        }
        let tens = if twos > fives { twos } else { fives };
        let mut extra = 0;
        while extra < tens - twos {
            numerator = match numerator.checked_mul(2) {
                Some(value) => value,
                None => return None,
            };
            extra += 1;
        }
        extra = 0;
        while extra < tens - fives {
            numerator = match numerator.checked_mul(5) {
                Some(value) => value,
                None => return None,
            };
            extra += 1;
        }
        power_of_ten = match power_of_ten.checked_sub(tens) {
            Some(value) => value,
            None => return None,
        };
        while numerator % 10 == 0 {
            numerator /= 10;
            power_of_ten = match power_of_ten.checked_add(1) {
                Some(value) => value,
                None => return None,
            };
        }
        match Rational::new(numerator, denominator) {
            Some(ratio) => Some(Self {
                ratio,
                power_of_ten,
                power_of_pi,
            }),
            None => None,
        }
    }

    /// The exact value of a decimal numeral.
    pub const fn from_decimal(value: Decimal) -> Option<Self> {
        Self::new(
            Rational::from_integer(value.significand()),
            value.exponent(),
            0,
        )
    }

    /// The exact value of a fraction.
    pub const fn from_rational(value: Rational) -> Option<Self> {
        Self::new(value, 0, 0)
    }

    /// The rational part, with its denominator coprime to ten.
    pub const fn ratio(self) -> Rational {
        self.ratio
    }

    /// The power of ten.
    pub const fn power_of_ten(self) -> i32 {
        self.power_of_ten
    }

    /// The power of π.
    pub const fn power_of_pi(self) -> i8 {
        self.power_of_pi
    }

    /// The value as a fraction, when it has no π in it and fits.
    pub const fn to_rational(self) -> Option<Rational> {
        if self.power_of_pi != 0 {
            return None;
        }
        match Rational::from_integer(10).checked_pow(self.power_of_ten) {
            Some(scale) => self.ratio.checked_mul(scale),
            None => None,
        }
    }

    /// The product, or `None` on overflow.
    pub const fn checked_mul(self, other: Self) -> Option<Self> {
        let ratio = match self.ratio.checked_mul(other.ratio) {
            Some(value) => value,
            None => return None,
        };
        let power_of_ten = match self.power_of_ten.checked_add(other.power_of_ten) {
            Some(value) => value,
            None => return None,
        };
        let power_of_pi = match self.power_of_pi.checked_add(other.power_of_pi) {
            Some(value) => value,
            None => return None,
        };
        Self::new(ratio, power_of_ten, power_of_pi)
    }

    /// The reciprocal, or `None` for zero or on overflow.
    pub const fn checked_recip(self) -> Option<Self> {
        let ratio = match self.ratio.checked_recip() {
            Some(value) => value,
            None => return None,
        };
        let power_of_ten = match self.power_of_ten.checked_neg() {
            Some(value) => value,
            None => return None,
        };
        let power_of_pi = match self.power_of_pi.checked_neg() {
            Some(value) => value,
            None => return None,
        };
        Self::new(ratio, power_of_ten, power_of_pi)
    }

    /// The quotient, or `None` for a zero divisor or on overflow.
    pub const fn checked_div(self, other: Self) -> Option<Self> {
        match other.checked_recip() {
            Some(reciprocal) => self.checked_mul(reciprocal),
            None => None,
        }
    }

    /// An integer power, or `None` on overflow.
    pub const fn checked_pow(self, exponent: i8) -> Option<Self> {
        let ratio = match self.ratio.checked_pow(exponent as i32) {
            Some(value) => value,
            None => return None,
        };
        let power_of_ten = match self.power_of_ten.checked_mul(exponent as i32) {
            Some(value) => value,
            None => return None,
        };
        let power_of_pi = match self.power_of_pi.checked_mul(exponent) {
            Some(value) => value,
            None => return None,
        };
        Self::new(ratio, power_of_ten, power_of_pi)
    }

    /// The nearest `f64`.
    pub fn to_f64(self) -> f64 {
        let decimal = Decimal::new(self.ratio.numerator(), self.power_of_ten).to_f64();
        decimal / self.ratio.denominator() as f64
            * std::f64::consts::PI.powi(self.power_of_pi.into())
    }
}

impl fmt::Display for Factor {
    /// Writes `0.3048`, `12e2/3937`, `π/180` style: the numerator as a
    /// decimal, the denominator if any, then the power of π.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let numerator = Decimal::new(self.ratio.numerator(), self.power_of_ten);
        let pi = self.power_of_pi;
        let bare_pi = pi != 0 && numerator == Decimal::new(1, 0);
        if !bare_pi {
            write!(f, "{numerator}")?;
        }
        if pi != 0 {
            if !bare_pi {
                f.write_str("·")?;
            }
            f.write_str("π")?;
            if pi != 1 {
                f.write_str(&superscript(i32::from(pi)))?;
            }
        }
        if self.ratio.denominator() != 1 {
            write!(f, "/{}", self.ratio.denominator())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Factor;
    use crate::{Decimal, Rational};

    fn f(numerator: i128, denominator: i128, ten: i32, pi: i8) -> Factor {
        Factor::new(Rational::new(numerator, denominator).unwrap(), ten, pi).unwrap()
    }

    #[test]
    fn the_form_is_canonical() {
        assert_eq!(f(2, 5, 0, 0), f(4, 1, -1, 0));
        assert_eq!(f(1, 8, 0, 0), f(125, 1, -3, 0));
        assert_eq!(f(3048, 1, -4, 0), f(3048, 10000, 0, 0));
        assert_eq!(
            f(1200, 3937, 0, 0).ratio(),
            Rational::new(12, 3937).unwrap()
        );
        assert_eq!(f(1200, 3937, 0, 0).power_of_ten(), 2);
        assert_eq!(
            Factor::from_decimal(Decimal::new(1000, 0)).unwrap(),
            f(1, 1, 3, 0)
        );
    }

    #[test]
    fn arithmetic_is_exact() {
        let inch = f(254, 1, -4, 0);
        let foot = inch.checked_mul(f(12, 1, 0, 0)).unwrap();
        assert_eq!(foot, f(3048, 1, -4, 0));
        let degree = f(1, 180, 0, 1);
        assert_eq!(degree.checked_mul(f(180, 1, 0, -1)).unwrap(), Factor::ONE);
        assert_eq!(foot.checked_div(inch).unwrap(), f(12, 1, 0, 0));
        assert_eq!(foot.checked_pow(2).unwrap(), f(9290304, 1, -8, 0));
        assert_eq!(degree.to_rational(), None);
        assert_eq!(foot.to_rational(), Rational::new(381, 1250));
        assert!((degree.to_f64() - std::f64::consts::PI / 180.0).abs() < 1e-18);
    }

    #[test]
    fn display_names_the_parts() {
        assert_eq!(f(3048, 1, -4, 0).to_string(), "0.3048");
        assert_eq!(f(1, 180, 0, 1).to_string(), "0.05·π/9");
        assert_eq!(f(1, 1, 0, 1).to_string(), "π");
        assert_eq!(f(1200, 3937, 0, 0).to_string(), "12e2/3937");
    }
}
