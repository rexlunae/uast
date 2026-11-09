//! Decimal numerals, exactly as stated.

use crate::Rational;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use crate::ParseDecimalError;

/// A decimal numeral: `significand × 10^exponent`, exactly.
///
/// This is the value a model file or a measurement *states*, and the stated
/// precision is part of it: `1.50` (significand 150, exponent −2) claims three
/// significant figures and `1.5` claims two, so the two are different
/// `Decimal`s even though they are the same number. Equality is therefore of
/// the numeral; [`Decimal::cmp_value`] and [`Decimal::to_rational`] compare and
/// compute by value.
///
/// Every literal written in decimal or scientific notation with at most 38
/// significant digits is held without rounding. It serializes as its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Decimal {
    significand: i128,
    exponent: i32,
}

impl Decimal {
    /// `significand × 10^exponent`.
    pub const fn new(significand: i128, exponent: i32) -> Self {
        Self {
            significand,
            exponent,
        }
    }

    /// An integer, with exponent zero.
    pub const fn from_integer(value: i128) -> Self {
        Self::new(value, 0)
    }

    /// The digits as an integer, with the sign.
    pub const fn significand(self) -> i128 {
        self.significand
    }

    /// The power of ten the significand is scaled by.
    pub const fn exponent(self) -> i32 {
        self.exponent
    }

    /// Whether the value is zero.
    pub const fn is_zero(self) -> bool {
        self.significand == 0
    }

    /// How many significant digits the numeral states: the digits of the
    /// significand, so `1.50` has three and `0.0015` has two. Zero states one.
    pub fn significant_digits(self) -> u32 {
        match self.significand.unsigned_abs().checked_ilog10() {
            Some(log) => log + 1,
            None => 1,
        }
    }

    /// The exact value as a fraction, or `None` when `10^|exponent|` does not
    /// fit an `i128` alongside the significand.
    pub fn to_rational(self) -> Option<Rational> {
        let scale = Rational::from_integer(10).checked_pow(self.exponent)?;
        Rational::from_integer(self.significand).checked_mul(scale)
    }

    /// The nearest `f64`. Parsing the text form rounds once, rather than
    /// multiplying a rounded power of ten.
    pub fn to_f64(self) -> f64 {
        format!("{}e{}", self.significand, self.exponent)
            .parse()
            .unwrap_or(f64::NAN)
    }

    /// Compares by value, ignoring stated precision: `1.50` and `1.5` are equal.
    pub fn cmp_value(&self, other: &Self) -> Ordering {
        let (left, right) = (self.significand, other.significand);
        match (left.signum(), right.signum()) {
            (a, b) if a != b => return a.cmp(&b),
            (0, 0) => return Ordering::Equal,
            _ => {}
        }
        // Same sign and both nonzero: compare magnitudes by aligning digits.
        let order = compare_magnitude(
            left.unsigned_abs(),
            self.exponent,
            right.unsigned_abs(),
            other.exponent,
        );
        if left < 0 { order.reverse() } else { order }
    }
}

/// Compares `a × 10^ea` with `b × 10^eb` for positive `a` and `b`.
fn compare_magnitude(a: u128, ea: i32, b: u128, eb: i32) -> Ordering {
    // Order of magnitude of the leading digit first.
    let lead_a = i64::from(a.ilog10()) + i64::from(ea);
    let lead_b = i64::from(b.ilog10()) + i64::from(eb);
    if lead_a != lead_b {
        return lead_a.cmp(&lead_b);
    }
    // Same leading power: pad the shorter significand with zeros. The
    // difference in exponents is at most 38 here because both leads agree.
    let (mut a, mut b) = (a, b);
    match ea.cmp(&eb) {
        Ordering::Greater => {
            for _ in 0..(ea - eb) {
                match a.checked_mul(10) {
                    Some(value) => a = value,
                    None => return Ordering::Greater,
                }
            }
        }
        Ordering::Less => {
            for _ in 0..(eb - ea) {
                match b.checked_mul(10) {
                    Some(value) => b = value,
                    None => return Ordering::Less,
                }
            }
        }
        Ordering::Equal => {}
    }
    a.cmp(&b)
}

impl fmt::Display for Decimal {
    /// Writes positional notation when the exponent is not positive
    /// (`-0.0150`) and `<digits>e<exponent>` when it is (`15e2`), so that the
    /// text reads back to the same significand and exponent.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.exponent > 0 {
            return write!(f, "{}e{}", self.significand, self.exponent);
        }
        let digits = self.significand.unsigned_abs().to_string();
        let sign = if self.significand < 0 { "-" } else { "" };
        let fraction = self.exponent.unsigned_abs() as usize;
        if fraction == 0 {
            return write!(f, "{sign}{digits}");
        }
        if fraction > 40 {
            return write!(f, "{}e{}", self.significand, self.exponent);
        }
        if digits.len() > fraction {
            let (whole, rest) = digits.split_at(digits.len() - fraction);
            write!(f, "{sign}{whole}.{rest}")
        } else {
            let zeros = "0".repeat(fraction - digits.len());
            write!(f, "{sign}0.{zeros}{digits}")
        }
    }
}

impl FromStr for Decimal {
    type Err = ParseDecimalError;

    /// Reads `[+-]digits[.digits][(e|E)[+-]digits]`, with at least one digit
    /// before the exponent. A leading `+` is accepted and not kept.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let error = || ParseDecimalError(text.to_string());
        let (mantissa, exponent) = match text.find(['e', 'E']) {
            Some(at) => (&text[..at], Some(&text[at + 1..])),
            None => (text, None),
        };
        let (negative, mantissa) = match mantissa.as_bytes().first() {
            Some(b'-') => (true, &mantissa[1..]),
            Some(b'+') => (false, &mantissa[1..]),
            _ => (false, mantissa),
        };
        let (whole, fraction) = match mantissa.split_once('.') {
            Some((whole, fraction)) => (whole, fraction),
            None => (mantissa, ""),
        };
        let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if whole.len() + fraction.len() == 0 || !all_digits(whole) || !all_digits(fraction) {
            return Err(error());
        }
        // Accumulate with the sign already applied, so that the most negative
        // significand (whose magnitude has no positive `i128`) still reads.
        let mut significand: i128 = 0;
        for byte in whole.bytes().chain(fraction.bytes()) {
            let digit = i128::from(byte - b'0');
            significand = significand
                .checked_mul(10)
                .and_then(|value| {
                    if negative {
                        value.checked_sub(digit)
                    } else {
                        value.checked_add(digit)
                    }
                })
                .ok_or_else(error)?;
        }
        let stated = match exponent {
            None => 0,
            Some(exponent) => {
                let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
                if digits.is_empty() || !all_digits(digits) {
                    return Err(error());
                }
                exponent.parse::<i32>().map_err(|_| error())?
            }
        };
        let fraction_digits = i32::try_from(fraction.len()).map_err(|_| error())?;
        let exponent = stated.checked_sub(fraction_digits).ok_or_else(error)?;
        Ok(Self::new(significand, exponent))
    }
}

impl TryFrom<String> for Decimal {
    type Error = ParseDecimalError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Decimal> for String {
    fn from(value: Decimal) -> Self {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::Decimal;
    use crate::Rational;
    use std::cmp::Ordering;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    #[test]
    fn reads_positional_and_scientific_notation() {
        assert_eq!(d("1.50"), Decimal::new(150, -2));
        assert_eq!(d("-0.0015"), Decimal::new(-15, -4));
        assert_eq!(d("6.02214076e23"), Decimal::new(602214076, 15));
        assert_eq!(d("1.602176634E-19"), Decimal::new(1602176634, -28));
        assert_eq!(d("+42"), Decimal::new(42, 0));
        assert_eq!(d(".5"), Decimal::new(5, -1));
        assert_eq!(d("5."), Decimal::new(5, 0));
        for bad in ["", ".", "e3", "1e", "1.2.3", "1e+", "--1", "1x", "١"] {
            assert!(bad.parse::<Decimal>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn precision_is_part_of_the_numeral_but_not_of_the_value() {
        assert_ne!(d("1.50"), d("1.5"));
        assert_eq!(d("1.50").cmp_value(&d("1.5")), Ordering::Equal);
        assert_eq!(d("1.50").significant_digits(), 3);
        assert_eq!(d("0.0015").significant_digits(), 2);
        assert_eq!(d("1.5e3").cmp_value(&d("1499.9")), Ordering::Greater);
        assert_eq!(d("-2").cmp_value(&d("-10")), Ordering::Greater);
        assert_eq!(d("0").cmp_value(&d("0.000")), Ordering::Equal);
        assert_eq!(d("-1").cmp_value(&d("0")), Ordering::Less);
        assert_eq!(d("1e-40").cmp_value(&d("1e40")), Ordering::Less);
    }

    #[test]
    fn display_reads_back_to_the_same_numeral() {
        for text in [
            "1.50",
            "-0.0015",
            "15e2",
            "0",
            "42",
            "1.602176634e-19",
            "6.02214076e23",
            "1e-60",
        ] {
            let value = d(text);
            assert_eq!(d(&value.to_string()), value, "{text}");
        }
        assert_eq!(d("1.50").to_string(), "1.50");
        assert_eq!(d("-0.0015").to_string(), "-0.0015");
        assert_eq!(d("1.5e3").to_string(), "15e2");
        assert_eq!(serde_json::to_string(&d("1.50")).unwrap(), "\"1.50\"");
        for extreme in [
            Decimal::from_integer(i128::MIN),
            Decimal::new(i128::MAX, -3),
        ] {
            let json = serde_json::to_string(&extreme).unwrap();
            assert_eq!(serde_json::from_str::<Decimal>(&json).unwrap(), extreme);
        }
    }

    #[test]
    fn converts_to_exact_and_floating_values() {
        assert_eq!(d("0.25").to_rational(), Rational::new(1, 4));
        assert_eq!(d("2.5e3").to_rational(), Some(Rational::from_integer(2500)));
        assert_eq!(d("1e200").to_rational(), None);
        assert_eq!(d("9.81").to_f64(), 9.81);
        assert_eq!(d("1.602176634e-19").to_f64(), 1.602176634e-19);
    }
}
