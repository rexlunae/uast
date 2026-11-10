//! A polynomial with rational coefficients.

use std::collections::BTreeMap;
use std::fmt;

use uast_core::Rational;

use crate::{MathExpression, MathExpressionKind, MathSymbol, Monomial, Variable};

/// A polynomial in any number of variables with exact rational coefficients,
/// in normal form: each monomial once, with a nonzero coefficient. Two
/// polynomials are equal exactly when they are the same polynomial, so
/// `(x+1)²` and `x² + 2x + 1` read to equal values.
///
/// ```
/// use uast_math::{Conventions, Interpretation, LatexReader, Polynomial};
///
/// let read = |source| {
///     let tree = LatexReader::parse(source).unwrap();
///     let meaning = Interpretation::of(&tree, &Conventions::default());
///     Polynomial::from_expression(meaning.expression()).unwrap()
/// };
/// assert_eq!(read("(x+1)^2"), read("x^2 + 2x + 1"));
/// assert_eq!(read("(x+1)^2").to_string(), "x^2 + 2*x + 1");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Polynomial {
    terms: BTreeMap<Monomial, Rational>,
}

/// The largest power a polynomial is raised to when it is expanded.
const MAXIMUM_POWER: i128 = 64;

impl Polynomial {
    /// The zero polynomial.
    pub fn zero() -> Self {
        Self::default()
    }

    /// A constant.
    pub fn constant(value: Rational) -> Self {
        let mut terms = BTreeMap::new();
        if !value.is_zero() {
            terms.insert(Monomial::one(), value);
        }
        Self { terms }
    }

    /// A variable.
    pub fn variable(variable: Variable) -> Self {
        Self {
            terms: BTreeMap::from([(Monomial::of(variable), Rational::from_integer(1))]),
        }
    }

    /// The monomials and their coefficients, none of them zero.
    pub fn terms(&self) -> impl Iterator<Item = (&Monomial, Rational)> {
        self.terms
            .iter()
            .map(|(monomial, &coefficient)| (monomial, coefficient))
    }

    /// Whether this is the zero polynomial.
    pub fn is_zero(&self) -> bool {
        self.terms.is_empty()
    }

    /// The constant this polynomial is, if it has no variables.
    pub fn as_constant(&self) -> Option<Rational> {
        match self.terms.iter().next() {
            None => Some(Rational::from_integer(0)),
            Some((monomial, &coefficient)) if self.terms.len() == 1 && monomial.degree() == 0 => {
                Some(coefficient)
            }
            _ => None,
        }
    }

    /// The highest degree of its monomials; `0` for a constant or zero.
    pub fn degree(&self) -> u32 {
        self.terms.keys().map(Monomial::degree).max().unwrap_or(0)
    }

    /// The variables that occur in it, sorted.
    pub fn unknowns(&self) -> Vec<Variable> {
        let mut unknowns: Vec<Variable> = self
            .terms
            .keys()
            .flat_map(|monomial| {
                monomial
                    .factors()
                    .iter()
                    .map(|(variable, _)| variable.clone())
            })
            .collect();
        unknowns.sort();
        unknowns.dedup();
        unknowns
    }

    /// The sum, or `None` on overflow.
    pub fn checked_add(&self, other: &Self) -> Option<Self> {
        let mut terms = self.terms.clone();
        for (monomial, coefficient) in &other.terms {
            let sum = match terms.get(monomial) {
                Some(known) => known.checked_add(*coefficient)?,
                None => *coefficient,
            };
            if sum.is_zero() {
                terms.remove(monomial);
            } else {
                terms.insert(monomial.clone(), sum);
            }
        }
        Some(Self { terms })
    }

    /// The negation, or `None` on overflow.
    pub fn checked_neg(&self) -> Option<Self> {
        let mut terms = BTreeMap::new();
        for (monomial, coefficient) in &self.terms {
            terms.insert(monomial.clone(), coefficient.checked_neg()?);
        }
        Some(Self { terms })
    }

    /// The difference, or `None` on overflow.
    pub fn checked_sub(&self, other: &Self) -> Option<Self> {
        self.checked_add(&other.checked_neg()?)
    }

    /// The product, or `None` on overflow.
    pub fn checked_mul(&self, other: &Self) -> Option<Self> {
        let mut product = Self::zero();
        for (left, a) in &self.terms {
            for (right, b) in &other.terms {
                let term = Self {
                    terms: BTreeMap::from([(left.checked_mul(right)?, a.checked_mul(*b)?)]),
                };
                product = product.checked_add(&term)?;
            }
        }
        Some(product)
    }

    /// This polynomial to a power, or `None` on overflow.
    pub fn checked_pow(&self, exponent: u32) -> Option<Self> {
        let mut result = Self::constant(Rational::from_integer(1));
        let mut base = self.clone();
        let mut exponent = exponent;
        while exponent > 0 {
            if exponent & 1 == 1 {
                result = result.checked_mul(&base)?;
            }
            exponent >>= 1;
            if exponent > 0 {
                base = base.checked_mul(&base)?;
            }
        }
        Some(result)
    }

    /// The polynomial an expression is, when it is one: numbers and variables
    /// combined by `+`, `−`, `×`, division by a nonzero constant, and
    /// whole powers (up to 64). Anything else, or an overflow, is `None`.
    pub fn from_expression(expression: &MathExpression) -> Option<Self> {
        match expression.kind() {
            MathExpressionKind::Number(value) => Some(Self::constant(*value)),
            MathExpressionKind::Variable(variable) => Some(Self::variable(variable.clone())),
            MathExpressionKind::Apply { head, arguments } => {
                let MathExpressionKind::Symbol(symbol) = head.kind() else {
                    return None;
                };
                let operands = arguments
                    .iter()
                    .map(Self::from_expression)
                    .collect::<Option<Vec<_>>>()?;
                match (symbol, operands.as_slice()) {
                    (MathSymbol::Plus, _) => operands
                        .iter()
                        .try_fold(Self::zero(), |sum, operand| sum.checked_add(operand)),
                    (MathSymbol::Times, _) => operands.iter().try_fold(
                        Self::constant(Rational::from_integer(1)),
                        |product, operand| product.checked_mul(operand),
                    ),
                    (MathSymbol::Minus, [left, right]) => left.checked_sub(right),
                    (MathSymbol::UnaryMinus, [operand]) => operand.checked_neg(),
                    (MathSymbol::Divide, [numerator, denominator]) => {
                        let reciprocal = denominator.as_constant()?.checked_recip()?;
                        numerator.checked_mul(&Self::constant(reciprocal))
                    }
                    (MathSymbol::Power, [base, exponent]) => {
                        let exponent = exponent.as_constant()?;
                        if !exponent.is_integer()
                            || exponent.is_negative()
                            || exponent.numerator() > MAXIMUM_POWER
                        {
                            return None;
                        }
                        base.checked_pow(u32::try_from(exponent.numerator()).ok()?)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// Terms by descending degree, then by their variables: `x^2 + 2*x + 1`.
impl fmt::Display for Polynomial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.terms.is_empty() {
            return f.write_str("0");
        }
        let mut terms: Vec<_> = self.terms.iter().collect();
        terms.sort_by(|(a, _), (b, _)| b.degree().cmp(&a.degree()).then_with(|| graded(a, b)));
        for (index, (monomial, coefficient)) in terms.into_iter().enumerate() {
            let negative = coefficient.is_negative();
            let magnitude = if negative {
                coefficient.checked_neg().unwrap_or(*coefficient)
            } else {
                *coefficient
            };
            match (index, negative) {
                (0, true) => f.write_str("-")?,
                (0, false) => {}
                (_, true) => f.write_str(" - ")?,
                (_, false) => f.write_str(" + ")?,
            }
            // A coefficient with no positive counterpart (a numerator of
            // `i128::MIN`) prints its own sign, which the term already wrote.
            let written = magnitude.to_string();
            let magnitude_text = written.strip_prefix('-').unwrap_or(&written);
            let unit = magnitude == Rational::from_integer(1);
            match (monomial.degree(), unit) {
                (0, _) => write!(f, "{magnitude_text}")?,
                (_, true) => write!(f, "{monomial}")?,
                (_, false) => write!(f, "{magnitude_text}*{monomial}")?,
            }
        }
        Ok(())
    }
}

/// Monomials of one degree in lexicographic order, with higher powers of
/// earlier variables first: `x²`, `xy`, `y²`.
fn graded(a: &Monomial, b: &Monomial) -> std::cmp::Ordering {
    let power = |monomial: &Monomial, variable: &Variable| {
        monomial
            .factors()
            .iter()
            .find(|(known, _)| known == variable)
            .map_or(0, |(_, power)| *power)
    };
    let mut variables: Vec<&Variable> = a
        .factors()
        .iter()
        .chain(b.factors())
        .map(|(variable, _)| variable)
        .collect();
    variables.sort();
    variables.dedup();
    variables
        .into_iter()
        .map(|variable| power(b, variable).cmp(&power(a, variable)))
        .find(|ordering| ordering.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}
