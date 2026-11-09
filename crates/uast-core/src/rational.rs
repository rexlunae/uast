//! Exact fractions.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use crate::ParseRationalError;

/// An exact fraction of two `i128`s, always in lowest terms with a positive
/// denominator.
///
/// Because the form is canonical, the derived `Eq` and `Hash` are equality of
/// value: `2/4` and `1/2` are the same `Rational`. Arithmetic is checked and
/// answers `None` rather than rounding or wrapping when a result does not fit,
/// because a value this type holds is meant to be exact.
///
/// It serializes as its text, `"3/4"` or `"-5"`, so that JSON readers in
/// languages without 128-bit integers keep every digit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rational {
    numerator: i128,
    denominator: i128,
}

impl Rational {
    /// Zero.
    pub const ZERO: Self = Self {
        numerator: 0,
        denominator: 1,
    };
    /// One.
    pub const ONE: Self = Self {
        numerator: 1,
        denominator: 1,
    };

    /// `numerator / denominator` in lowest terms, or `None` when the
    /// denominator is zero or the value cannot be written with `i128`s.
    pub const fn new(numerator: i128, denominator: i128) -> Option<Self> {
        if denominator == 0 {
            return None;
        }
        let divisor = gcd(numerator.unsigned_abs(), denominator.unsigned_abs());
        let numerator_magnitude = numerator.unsigned_abs() / divisor;
        let denominator_magnitude = denominator.unsigned_abs() / divisor;
        let negative = (numerator < 0) != (denominator < 0);
        if denominator_magnitude > i128::MAX as u128 {
            return None;
        }
        let numerator = if negative {
            // -2^127 is the one magnitude that fits only as a negative.
            if numerator_magnitude > i128::MAX as u128 + 1 {
                return None;
            }
            (numerator_magnitude as i128).wrapping_neg()
        } else {
            if numerator_magnitude > i128::MAX as u128 {
                return None;
            }
            numerator_magnitude as i128
        };
        let denominator = denominator_magnitude as i128;
        Some(Self {
            numerator,
            denominator,
        })
    }

    /// An integer as a fraction.
    pub const fn from_integer(value: i128) -> Self {
        Self {
            numerator: value,
            denominator: 1,
        }
    }

    /// The numerator, carrying the sign.
    pub const fn numerator(self) -> i128 {
        self.numerator
    }

    /// The denominator, always positive.
    pub const fn denominator(self) -> i128 {
        self.denominator
    }

    /// Whether the value is zero.
    pub const fn is_zero(self) -> bool {
        self.numerator == 0
    }

    /// Whether the value is a whole number.
    pub const fn is_integer(self) -> bool {
        self.denominator == 1
    }

    /// Whether the value is below zero.
    pub const fn is_negative(self) -> bool {
        self.numerator < 0
    }

    /// The negation, or `None` for the one numerator that has none.
    pub const fn checked_neg(self) -> Option<Self> {
        match self.numerator.checked_neg() {
            Some(numerator) => Some(Self {
                numerator,
                denominator: self.denominator,
            }),
            None => None,
        }
    }

    /// The reciprocal, or `None` for zero.
    pub const fn checked_recip(self) -> Option<Self> {
        Self::new(self.denominator, self.numerator)
    }

    /// The sum, or `None` when the reduced result does not fit.
    ///
    /// The numerator over the common denominator is formed in 256 bits, so a
    /// sum such as `MAX/2 + MAX/2` whose unreduced numerator overflows `i128`
    /// but whose reduced value fits is still found.
    pub const fn checked_add(self, other: Self) -> Option<Self> {
        let (a, b) = (self.numerator, self.denominator.unsigned_abs());
        let (c, d) = (other.numerator, other.denominator.unsigned_abs());
        let common = gcd(b, d);
        let (b_part, d_part) = (b / common, d / common);
        // t = a·(d/g) + c·(b/g), as a sign and a 256-bit magnitude.
        let left = wide_mul(a.unsigned_abs(), d_part);
        let right = wide_mul(c.unsigned_abs(), b_part);
        let (negative, magnitude) = wide_signed_add(a < 0, left, c < 0, right);
        // Only factors of the common denominator can cancel (Knuth 4.5.1).
        let cancel = gcd(wide_rem(magnitude, common), common);
        let cancel = if cancel == 0 { 1 } else { cancel };
        let reduced = wide_div(magnitude, cancel);
        if reduced.0 != 0 {
            return None;
        }
        let numerator = reduced.1;
        let denominator = match b_part.checked_mul(d / cancel) {
            Some(value) if value <= i128::MAX as u128 => value as i128,
            _ => return None,
        };
        let numerator = if negative {
            if numerator > i128::MAX as u128 + 1 {
                return None;
            }
            (numerator as i128).wrapping_neg()
        } else {
            if numerator > i128::MAX as u128 {
                return None;
            }
            numerator as i128
        };
        Self::new(numerator, denominator)
    }

    /// The difference, or `None` on overflow.
    pub const fn checked_sub(self, other: Self) -> Option<Self> {
        match other.checked_neg() {
            Some(negated) => self.checked_add(negated),
            None => None,
        }
    }

    /// The product, or `None` on overflow.
    ///
    /// Common factors are cancelled across the two fractions before
    /// multiplying, so a product whose result fits is found even when the
    /// unreduced one would not.
    pub const fn checked_mul(self, other: Self) -> Option<Self> {
        let first = gcd(
            self.numerator.unsigned_abs(),
            other.denominator.unsigned_abs(),
        ) as i128;
        let second = gcd(
            other.numerator.unsigned_abs(),
            self.denominator.unsigned_abs(),
        ) as i128;
        let first = if first == 0 { 1 } else { first };
        let second = if second == 0 { 1 } else { second };
        let numerator = match (self.numerator / first).checked_mul(other.numerator / second) {
            Some(value) => value,
            None => return None,
        };
        let denominator = match (self.denominator / second).checked_mul(other.denominator / first) {
            Some(value) => value,
            None => return None,
        };
        Self::new(numerator, denominator)
    }

    /// The quotient, or `None` when dividing by zero or on overflow.
    pub const fn checked_div(self, other: Self) -> Option<Self> {
        match other.checked_recip() {
            Some(reciprocal) => self.checked_mul(reciprocal),
            None => None,
        }
    }

    /// The value raised to an integer power, or `None` on overflow or for a
    /// negative power of zero. `0^0` is one.
    pub const fn checked_pow(self, exponent: i32) -> Option<Self> {
        let base = if exponent < 0 {
            match self.checked_recip() {
                Some(reciprocal) => reciprocal,
                None => return None,
            }
        } else {
            self
        };
        let mut remaining = exponent.unsigned_abs();
        let mut result = Self::ONE;
        let mut square = base;
        while remaining > 0 {
            if remaining & 1 == 1 {
                result = match result.checked_mul(square) {
                    Some(value) => value,
                    None => return None,
                };
            }
            remaining >>= 1;
            if remaining > 0 {
                square = match square.checked_mul(square) {
                    Some(value) => value,
                    None => return None,
                };
            }
        }
        Some(result)
    }

    /// The nearest `f64`, for display and for consumers that compute in
    /// floating point.
    pub fn to_f64(self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }
}

/// The full 256-bit product of two magnitudes, as (high, low) halves.
const fn wide_mul(left: u128, right: u128) -> (u128, u128) {
    const MASK: u128 = u64::MAX as u128;
    let (left_high, left_low) = (left >> 64, left & MASK);
    let (right_high, right_low) = (right >> 64, right & MASK);
    let low_low = left_low * right_low;
    let low_high = left_low * right_high;
    let high_low = left_high * right_low;
    let high_high = left_high * right_high;
    let middle = (low_low >> 64) + (low_high & MASK) + (high_low & MASK);
    let low = (low_low & MASK) | (middle << 64);
    let high = high_high + (low_high >> 64) + (high_low >> 64) + (middle >> 64);
    (high, low)
}

/// Adds two signed 256-bit magnitudes, each below 2^255.
const fn wide_signed_add(
    left_negative: bool,
    left: (u128, u128),
    right_negative: bool,
    right: (u128, u128),
) -> (bool, (u128, u128)) {
    if left_negative == right_negative {
        let (low, carry) = left.1.overflowing_add(right.1);
        let high = left.0 + right.0 + carry as u128;
        return (left_negative, (high, low));
    }
    let left_larger = left.0 > right.0 || (left.0 == right.0 && left.1 >= right.1);
    let (big, small, negative) = if left_larger {
        (left, right, left_negative)
    } else {
        (right, left, right_negative)
    };
    let (low, borrow) = big.1.overflowing_sub(small.1);
    let high = big.0 - small.0 - borrow as u128;
    let negative = negative && (high != 0 || low != 0);
    (negative, (high, low))
}

/// The quotient of a 256-bit magnitude by a nonzero `u128`, by long division.
const fn wide_div(value: (u128, u128), divisor: u128) -> (u128, u128) {
    wide_div_rem(value, divisor).0
}

/// The remainder of a 256-bit magnitude by a nonzero `u128`.
const fn wide_rem(value: (u128, u128), divisor: u128) -> u128 {
    wide_div_rem(value, divisor).1
}

const fn wide_div_rem(value: (u128, u128), divisor: u128) -> ((u128, u128), u128) {
    let mut quotient = (0u128, 0u128);
    let mut remainder = 0u128;
    let mut bit = 256;
    while bit > 0 {
        bit -= 1;
        let next = if bit >= 128 {
            (value.0 >> (bit - 128)) & 1
        } else {
            (value.1 >> bit) & 1
        };
        let carry = remainder >> 127;
        remainder = (remainder << 1) | next;
        if carry == 1 || remainder >= divisor {
            remainder = remainder.wrapping_sub(divisor);
            if bit >= 128 {
                quotient.0 |= 1 << (bit - 128);
            } else {
                quotient.1 |= 1 << bit;
            }
        }
    }
    (quotient, remainder)
}

/// Euclid's algorithm over magnitudes; `gcd(0, 0)` is zero.
const fn gcd(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left
}

impl Ord for Rational {
    /// Orders by value without overflow, by comparing the integer parts and
    /// then the reciprocals of the remainders (a continued-fraction walk).
    fn cmp(&self, other: &Self) -> Ordering {
        let (mut left_num, mut left_den) = (self.numerator, self.denominator);
        let (mut right_num, mut right_den) = (other.numerator, other.denominator);
        // `reversed` flips the answer each time the walk takes reciprocals.
        let mut reversed = false;
        loop {
            let left_whole = left_num.div_euclid(left_den);
            let right_whole = right_num.div_euclid(right_den);
            if left_whole != right_whole {
                let order = left_whole.cmp(&right_whole);
                return if reversed { order.reverse() } else { order };
            }
            let left_rest = left_num.rem_euclid(left_den);
            let right_rest = right_num.rem_euclid(right_den);
            match (left_rest == 0, right_rest == 0) {
                (true, true) => return Ordering::Equal,
                (true, false) => {
                    let order = Ordering::Less;
                    return if reversed { order.reverse() } else { order };
                }
                (false, true) => {
                    let order = Ordering::Greater;
                    return if reversed { order.reverse() } else { order };
                }
                (false, false) => {
                    // a = w + r/d; comparing r1/d1 with r2/d2 is comparing d1/r1
                    // with d2/r2 reversed.
                    (left_num, left_den) = (left_den, left_rest);
                    (right_num, right_den) = (right_den, right_rest);
                    reversed = !reversed;
                }
            }
        }
    }
}

impl PartialOrd for Rational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl From<i64> for Rational {
    fn from(value: i64) -> Self {
        Self::from_integer(i128::from(value))
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.denominator == 1 {
            write!(f, "{}", self.numerator)
        } else {
            write!(f, "{}/{}", self.numerator, self.denominator)
        }
    }
}

impl FromStr for Rational {
    type Err = ParseRationalError;

    /// Reads `n` or `n/d`, where both are decimal integers and `d` is not zero.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let error = || ParseRationalError(text.to_string());
        let (numerator, denominator) = match text.split_once('/') {
            Some((numerator, denominator)) => (numerator, denominator),
            None => (text, "1"),
        };
        let numerator = numerator.trim().parse::<i128>().map_err(|_| error())?;
        let denominator = denominator.trim().parse::<i128>().map_err(|_| error())?;
        Self::new(numerator, denominator).ok_or_else(error)
    }
}

impl TryFrom<String> for Rational {
    type Error = ParseRationalError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Rational> for String {
    fn from(value: Rational) -> Self {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::Rational;

    fn r(numerator: i128, denominator: i128) -> Rational {
        Rational::new(numerator, denominator).unwrap()
    }

    #[test]
    fn construction_reduces_and_moves_the_sign_up() {
        assert_eq!(r(2, 4), r(1, 2));
        assert_eq!(r(3, -6).numerator(), -1);
        assert_eq!(r(3, -6).denominator(), 2);
        assert_eq!(r(0, -5), Rational::ZERO);
        assert_eq!(Rational::new(1, 0), None);
        // -i128::MIN does not exist, so this cannot be written with a positive denominator.
        assert_eq!(Rational::new(1, i128::MIN), None);
        assert_eq!(Rational::new(i128::MIN, i128::MIN), Some(Rational::ONE));
    }

    #[test]
    fn arithmetic_is_exact() {
        assert_eq!(r(1, 3).checked_add(r(1, 6)), Some(r(1, 2)));
        assert_eq!(r(1, 3).checked_sub(r(1, 2)), Some(r(-1, 6)));
        assert_eq!(r(2, 3).checked_mul(r(9, 4)), Some(r(3, 2)));
        assert_eq!(r(2, 3).checked_div(r(4, 9)), Some(r(3, 2)));
        assert_eq!(r(2, 3).checked_div(Rational::ZERO), None);
        assert_eq!(r(2, 3).checked_pow(3), Some(r(8, 27)));
        assert_eq!(r(2, 3).checked_pow(-2), Some(r(9, 4)));
        assert_eq!(Rational::ZERO.checked_pow(0), Some(Rational::ONE));
        assert_eq!(Rational::ZERO.checked_pow(-1), None);
    }

    #[test]
    fn overflow_is_none_not_a_wrap() {
        let big = Rational::from_integer(i128::MAX);
        assert_eq!(big.checked_add(Rational::ONE), None);
        assert_eq!(big.checked_mul(Rational::from_integer(2)), None);
        assert_eq!(Rational::from_integer(10).checked_pow(39), None);
        assert!(Rational::from_integer(10).checked_pow(38).is_some());
        // Cancelling first lets a product whose result fits succeed.
        let half_big = r(i128::MAX, 2);
        assert_eq!(half_big.checked_mul(r(2, i128::MAX)), Some(Rational::ONE));
        // A sum whose unreduced numerator overflows but whose value fits.
        assert_eq!(half_big.checked_add(half_big), Some(big));
        assert_eq!(r(i128::MIN, 3).checked_add(r(i128::MIN, 3)), None);
        assert_eq!(r(i128::MIN, 3).checked_add(r(i128::MAX, 3)), Some(r(-1, 3)));
        assert_eq!(
            Rational::from_integer(i128::MIN).checked_sub(Rational::ONE),
            None
        );
        assert_eq!(
            Rational::from_integer(i128::MIN + 1).checked_sub(Rational::ONE),
            Some(Rational::from_integer(i128::MIN))
        );
        assert_eq!(
            r(i128::MAX, 6).checked_sub(r(i128::MAX, 6)),
            Some(Rational::ZERO)
        );
        assert_eq!(r(-1, 7).checked_add(r(1, 6)), Some(r(1, 42)));
        assert_eq!(r(-1, i128::MAX).checked_add(r(1, i128::MAX - 1)), None);
    }

    #[test]
    fn ordering_is_by_value_and_never_overflows() {
        assert!(r(1, 3) < r(1, 2));
        assert!(r(-1, 2) < r(-1, 3));
        assert!(r(-7, 2) < r(-3, 1));
        let near = r(i128::MAX - 1, i128::MAX);
        let nearer = r(i128::MAX - 2, i128::MAX - 1);
        assert!(nearer < near);
        assert_eq!(r(6, 4).cmp(&r(3, 2)), std::cmp::Ordering::Equal);
    }

    #[test]
    fn text_and_serde_round_trip() {
        for value in [r(3, 4), r(-5, 1), Rational::ZERO, r(i128::MAX, 7)] {
            assert_eq!(value.to_string().parse::<Rational>().unwrap(), value);
            let json = serde_json::to_string(&value).unwrap();
            assert_eq!(serde_json::from_str::<Rational>(&json).unwrap(), value);
        }
        assert_eq!(serde_json::to_string(&r(-3, 4)).unwrap(), "\"-3/4\"");
        assert_eq!("6/8".parse::<Rational>().unwrap(), r(3, 4));
        assert!("1/0".parse::<Rational>().is_err());
        assert!("a/2".parse::<Rational>().is_err());
        assert!(serde_json::from_str::<Rational>("\"1/0\"").is_err());
    }
}
