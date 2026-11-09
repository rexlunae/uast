//! Exact evaluation of a formula's meaning over the rationals.

use std::cell::Cell;
use std::collections::BTreeMap;

use uast_core::Rational;

use crate::{EvaluationError, MathExpression, MathExpressionKind, MathSymbol, Variable};

/// Evaluates meanings exactly over the rationals, with values given to some
/// variables.
///
/// Arithmetic, whole and negative powers, exact roots, absolute value,
/// floor, ceiling, factorial, binomial, gcd, lcm, min, max, remainder, sums
/// and products over integer ranges, piecewise definitions, relations and
/// logic are evaluated; a value that is not rational (`√2`, `π`) is an
/// [`EvaluationError::Irrational`], never an approximation.
///
/// ```
/// use uast_core::Rational;
/// use uast_math::{Conventions, Evaluator, Interpretation, LatexReader, Variable};
///
/// let tree = LatexReader::parse(r"\sum_{i=1}^{n} i^2").unwrap();
/// let meaning = Interpretation::of(&tree, &Conventions::default());
/// let evaluator = Evaluator::new().with(Variable::new("n"), Rational::from_integer(10));
/// assert_eq!(evaluator.value(meaning.expression()), Ok(Rational::from_integer(385)));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Evaluator {
    values: BTreeMap<Variable, Rational>,
    /// Terms of sums and products evaluated so far in one evaluation.
    spent: Cell<i128>,
}

/// The most terms of sums and products one evaluation evaluates, however
/// they nest.
const MAXIMUM_TERMS: i128 = 100_000;

/// The largest whole number whose factorial is evaluated.
const MAXIMUM_FACTORIAL: i128 = 33;

impl Evaluator {
    /// An evaluator with no variable given a value.
    pub fn new() -> Self {
        Self::default()
    }

    /// This evaluator with `variable` given `value`.
    pub fn with(mut self, variable: Variable, value: Rational) -> Self {
        self.values.insert(variable, value);
        self
    }

    /// The exact value of a term.
    pub fn value(&self, expression: &MathExpression) -> Result<Rational, EvaluationError> {
        self.spent.set(0);
        self.number(expression)
    }

    /// The truth of a statement: a relation, a chain, or logic over them.
    pub fn truth(&self, expression: &MathExpression) -> Result<bool, EvaluationError> {
        self.spent.set(0);
        self.decide(expression)
    }

    fn number(&self, expression: &MathExpression) -> Result<Rational, EvaluationError> {
        match expression.kind() {
            MathExpressionKind::Number(value) => Ok(*value),
            MathExpressionKind::Variable(variable) => self
                .values
                .get(variable)
                .copied()
                .ok_or_else(|| EvaluationError::Unbound(variable.clone())),
            MathExpressionKind::Symbol(MathSymbol::Pi | MathSymbol::Infinity) => {
                Err(EvaluationError::Irrational)
            }
            MathExpressionKind::Symbol(symbol) => Err(EvaluationError::Unsupported(Some(*symbol))),
            MathExpressionKind::Apply { head, arguments } => {
                let MathExpressionKind::Symbol(symbol) = head.kind() else {
                    return Err(EvaluationError::Unsupported(None));
                };
                self.apply(*symbol, arguments)
            }
            MathExpressionKind::Bind { binder, .. } => {
                Err(EvaluationError::Unsupported(Some(*binder)))
            }
            MathExpressionKind::Text(_) => Err(EvaluationError::Unsupported(None)),
            MathExpressionKind::Error(_) => Err(EvaluationError::Unreadable),
        }
    }

    fn decide(&self, expression: &MathExpression) -> Result<bool, EvaluationError> {
        let (symbol, arguments) = match expression.kind() {
            MathExpressionKind::Symbol(MathSymbol::True) => return Ok(true),
            MathExpressionKind::Symbol(MathSymbol::False) => return Ok(false),
            MathExpressionKind::Apply { head, arguments } => match head.kind() {
                MathExpressionKind::Symbol(symbol) => (*symbol, arguments.as_slice()),
                _ => return Err(EvaluationError::Unsupported(None)),
            },
            MathExpressionKind::Error(_) => return Err(EvaluationError::Unreadable),
            _ => return Err(EvaluationError::WrongSort),
        };
        let compare = |test: fn(Rational, Rational) -> bool| -> Result<bool, EvaluationError> {
            let [left, right] = arguments else {
                return Err(EvaluationError::Unsupported(Some(symbol)));
            };
            Ok(test(self.number(left)?, self.number(right)?))
        };
        match symbol {
            MathSymbol::Eq => compare(|a, b| a == b),
            MathSymbol::Neq => compare(|a, b| a != b),
            MathSymbol::Lt => compare(|a, b| a < b),
            MathSymbol::Leq => compare(|a, b| a <= b),
            MathSymbol::Gt => compare(|a, b| a > b),
            MathSymbol::Geq => compare(|a, b| a >= b),
            MathSymbol::And => {
                for argument in arguments {
                    if !self.decide(argument)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            MathSymbol::Or => {
                for argument in arguments {
                    if self.decide(argument)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            MathSymbol::Not => match arguments {
                [operand] => Ok(!self.decide(operand)?),
                _ => Err(EvaluationError::Unsupported(Some(symbol))),
            },
            MathSymbol::Implies => match arguments {
                [premise, conclusion] => Ok(!self.decide(premise)? || self.decide(conclusion)?),
                _ => Err(EvaluationError::Unsupported(Some(symbol))),
            },
            MathSymbol::Equivalent => match arguments {
                [left, right] => Ok(self.decide(left)? == self.decide(right)?),
                _ => Err(EvaluationError::Unsupported(Some(symbol))),
            },
            MathSymbol::Xor => match arguments {
                [left, right] => Ok(self.decide(left)? != self.decide(right)?),
                _ => Err(EvaluationError::Unsupported(Some(symbol))),
            },
            MathSymbol::Divides => match arguments {
                [divisor, dividend] => {
                    let divisor = self.integer(divisor)?;
                    let dividend = self.integer(dividend)?;
                    Ok(if divisor == 0 {
                        dividend == 0
                    } else {
                        dividend
                            .checked_rem(divisor)
                            .ok_or(EvaluationError::Overflow)?
                            == 0
                    })
                }
                _ => Err(EvaluationError::Unsupported(Some(symbol))),
            },
            _ if is_term(symbol) => Err(EvaluationError::WrongSort),
            _ => Err(EvaluationError::Unsupported(Some(symbol))),
        }
    }

    fn apply(
        &self,
        symbol: MathSymbol,
        arguments: &[MathExpression],
    ) -> Result<Rational, EvaluationError> {
        use EvaluationError::{DivisionByZero, Irrational, Overflow, Unsupported};
        let unsupported = || Unsupported(Some(symbol));
        match symbol {
            MathSymbol::Plus => arguments
                .iter()
                .try_fold(Rational::from_integer(0), |sum, term| {
                    sum.checked_add(self.number(term)?).ok_or(Overflow)
                }),
            MathSymbol::Times => arguments
                .iter()
                .try_fold(Rational::from_integer(1), |product, factor| {
                    product.checked_mul(self.number(factor)?).ok_or(Overflow)
                }),
            MathSymbol::Minus => {
                let [left, right] = arguments else {
                    return Err(unsupported());
                };
                self.number(left)?
                    .checked_sub(self.number(right)?)
                    .ok_or(Overflow)
            }
            MathSymbol::UnaryMinus => {
                let [operand] = arguments else {
                    return Err(unsupported());
                };
                self.number(operand)?.checked_neg().ok_or(Overflow)
            }
            MathSymbol::Divide => {
                let [numerator, denominator] = arguments else {
                    return Err(unsupported());
                };
                let denominator = self.number(denominator)?;
                if denominator.is_zero() {
                    return Err(DivisionByZero);
                }
                self.number(numerator)?
                    .checked_div(denominator)
                    .ok_or(Overflow)
            }
            MathSymbol::Power => {
                let [base, exponent] = arguments else {
                    return Err(unsupported());
                };
                power(self.number(base)?, self.number(exponent)?)
            }
            MathSymbol::Root => {
                let [radicand, index] = arguments else {
                    return Err(unsupported());
                };
                let index = self.integer(index)?;
                let radicand = self.number(radicand)?;
                if index <= 0 {
                    return Err(Irrational);
                }
                let index = u32::try_from(index).map_err(|_| Irrational)?;
                root(radicand, index).ok_or(Irrational)
            }
            MathSymbol::Abs => {
                let [operand] = arguments else {
                    return Err(unsupported());
                };
                let value = self.number(operand)?;
                if value.is_negative() {
                    value.checked_neg().ok_or(Overflow)
                } else {
                    Ok(value)
                }
            }
            MathSymbol::Floor | MathSymbol::Ceiling => {
                let [operand] = arguments else {
                    return Err(unsupported());
                };
                let value = self.number(operand)?;
                let floor = value.numerator().div_euclid(value.denominator());
                let result = if symbol == MathSymbol::Ceiling && !value.is_integer() {
                    floor.checked_add(1).ok_or(Overflow)?
                } else {
                    floor
                };
                Ok(Rational::from_integer(result))
            }
            MathSymbol::Factorial => {
                let [operand] = arguments else {
                    return Err(unsupported());
                };
                let n = self.integer(operand)?;
                if !(0..=MAXIMUM_FACTORIAL).contains(&n) {
                    return Err(if n < 0 { unsupported() } else { Overflow });
                }
                Ok(Rational::from_integer((1..=n).product()))
            }
            MathSymbol::Binomial => {
                let [n, k] = arguments else {
                    return Err(unsupported());
                };
                binomial(self.integer(n)?, self.integer(k)?).map(Rational::from_integer)
            }
            MathSymbol::Gcd | MathSymbol::Lcm => {
                let values = arguments
                    .iter()
                    .map(|argument| self.integer(argument))
                    .collect::<Result<Vec<_>, _>>()?;
                let mut result: i128 = if symbol == MathSymbol::Gcd { 0 } else { 1 };
                for value in values {
                    let value = value.checked_abs().ok_or(Overflow)?;
                    result = if symbol == MathSymbol::Gcd {
                        gcd(result, value)
                    } else if value == 0 || result == 0 {
                        0
                    } else {
                        (result / gcd(result, value))
                            .checked_mul(value)
                            .ok_or(Overflow)?
                    };
                }
                Ok(Rational::from_integer(result))
            }
            MathSymbol::Min | MathSymbol::Max => {
                let values = arguments
                    .iter()
                    .map(|argument| self.number(argument))
                    .collect::<Result<Vec<_>, _>>()?;
                let chosen = if symbol == MathSymbol::Min {
                    values.into_iter().min()
                } else {
                    values.into_iter().max()
                };
                chosen.ok_or_else(unsupported)
            }
            MathSymbol::Remainder => {
                let [dividend, divisor] = arguments else {
                    return Err(unsupported());
                };
                let divisor = self.integer(divisor)?;
                if divisor == 0 {
                    return Err(DivisionByZero);
                }
                let dividend = self.integer(dividend)?;
                Ok(Rational::from_integer(
                    dividend.checked_rem_euclid(divisor).ok_or(Overflow)?,
                ))
            }
            MathSymbol::Sum | MathSymbol::Product => self.big(symbol, arguments),
            MathSymbol::Piecewise => {
                for piece in arguments {
                    match (piece.head_symbol(), piece.arguments()) {
                        (Some(MathSymbol::Piece), [value, condition]) => {
                            if self.decide(condition)? {
                                return self.number(value);
                            }
                        }
                        (Some(MathSymbol::Otherwise), [value]) => return self.number(value),
                        _ => return Err(unsupported()),
                    }
                }
                Err(unsupported())
            }
            MathSymbol::Exp | MathSymbol::Ln | MathSymbol::Log => {
                // Exact only where the answer is plainly rational.
                match (symbol, arguments) {
                    (MathSymbol::Exp, [x]) if self.number(x)?.is_zero() => {
                        Ok(Rational::from_integer(1))
                    }
                    (MathSymbol::Ln, [x]) if self.number(x)? == Rational::from_integer(1) => {
                        Ok(Rational::from_integer(0))
                    }
                    (MathSymbol::Log, [base, x]) => {
                        logarithm(self.number(base)?, self.number(x)?).ok_or(Irrational)
                    }
                    _ => Err(Irrational),
                }
            }
            _ if is_term(symbol) => Err(unsupported()),
            _ => Err(EvaluationError::WrongSort),
        }
    }

    /// `sum(integer_interval(a, b), lambda[i](body))` and its product.
    fn big(
        &self,
        symbol: MathSymbol,
        arguments: &[MathExpression],
    ) -> Result<Rational, EvaluationError> {
        use EvaluationError::{Overflow, TooManyTerms, Unsupported};
        let [range, body] = arguments else {
            return Err(Unsupported(Some(symbol)));
        };
        let (Some(MathSymbol::IntegerInterval), [low, high]) =
            (range.head_symbol(), range.arguments())
        else {
            return Err(Unsupported(Some(symbol)));
        };
        let MathExpressionKind::Bind {
            binder: MathSymbol::Lambda,
            variables,
            body,
        } = body.kind()
        else {
            return Err(Unsupported(Some(symbol)));
        };
        let [index] = variables.as_slice() else {
            return Err(Unsupported(Some(symbol)));
        };
        let low = self.integer(low)?;
        let high = self.integer(high)?;
        if high.saturating_sub(low) >= MAXIMUM_TERMS {
            return Err(TooManyTerms);
        }
        let mut result = Rational::from_integer(if symbol == MathSymbol::Sum { 0 } else { 1 });
        let mut inner = self.clone();
        for value in low..=high {
            let spent = inner.spent.get() + 1;
            if spent > MAXIMUM_TERMS {
                return Err(TooManyTerms);
            }
            inner.spent.set(spent);
            inner
                .values
                .insert(index.clone(), Rational::from_integer(value));
            let term = inner.number(body);
            self.spent.set(inner.spent.get());
            let term = term?;
            result = if symbol == MathSymbol::Sum {
                result.checked_add(term)
            } else {
                result.checked_mul(term)
            }
            .ok_or(Overflow)?;
        }
        Ok(result)
    }

    /// The value of a term that must be a whole number.
    fn integer(&self, expression: &MathExpression) -> Result<i128, EvaluationError> {
        let value = self.number(expression)?;
        if value.is_integer() {
            Ok(value.numerator())
        } else {
            Err(EvaluationError::Unsupported(None))
        }
    }
}

/// Whether a symbol is a function or operator on numbers, rather than a
/// relation or a connective.
fn is_term(symbol: MathSymbol) -> bool {
    !matches!(
        symbol,
        MathSymbol::Eq
            | MathSymbol::Neq
            | MathSymbol::Lt
            | MathSymbol::Gt
            | MathSymbol::Leq
            | MathSymbol::Geq
            | MathSymbol::Approx
            | MathSymbol::Identical
            | MathSymbol::And
            | MathSymbol::Or
            | MathSymbol::Not
            | MathSymbol::Implies
            | MathSymbol::Equivalent
            | MathSymbol::Xor
            | MathSymbol::Forall
            | MathSymbol::Exists
            | MathSymbol::In
            | MathSymbol::NotIn
            | MathSymbol::Subset
            | MathSymbol::ProperSubset
            | MathSymbol::Divides
            | MathSymbol::Defined
    )
}

/// `base` to a rational power, when the result is rational.
fn power(base: Rational, exponent: Rational) -> Result<Rational, EvaluationError> {
    use EvaluationError::{DivisionByZero, Irrational, Overflow};
    let numerator = i32::try_from(exponent.numerator()).map_err(|_| Overflow)?;
    let denominator = u32::try_from(exponent.denominator()).map_err(|_| Irrational)?;
    if base.is_zero() && numerator < 0 {
        return Err(DivisionByZero);
    }
    let base = if denominator == 1 {
        base
    } else {
        root(base, denominator).ok_or(Irrational)?
    };
    base.checked_pow(numerator).ok_or(Overflow)
}

/// The rational `index`-th root of `value`, when it has one.
fn root(value: Rational, index: u32) -> Option<Rational> {
    if value.is_negative() {
        if index.is_multiple_of(2) {
            return None;
        }
        return root(value.checked_neg()?, index)?.checked_neg();
    }
    let numerator = integer_root(value.numerator(), index)?;
    let denominator = integer_root(value.denominator(), index)?;
    Rational::new(numerator, denominator)
}

/// The exact `index`-th root of a non-negative whole number.
fn integer_root(value: i128, index: u32) -> Option<i128> {
    if value < 2 || index == 1 {
        return Some(value);
    }
    // Binary search for the largest root whose power does not exceed the
    // value, in whole numbers throughout (a float's estimate can be far off
    // for a large value), then check that it is exact.
    let (mut low, mut high) = (1_i128, value);
    while low < high {
        let middle = low + (high - low + 1) / 2;
        match middle.checked_pow(index) {
            Some(power) if power <= value => low = middle,
            _ => high = middle - 1,
        }
    }
    (low.checked_pow(index) == Some(value)).then_some(low)
}

/// `log_base(x)` when it is rational: `log_2 8 = 3`, `log_4 2 = 1/2`.
fn logarithm(base: Rational, x: Rational) -> Option<Rational> {
    if base.is_negative() || base.is_zero() || base == Rational::from_integer(1) {
        return None;
    }
    if x == Rational::from_integer(1) {
        return Some(Rational::from_integer(0));
    }
    // Small exponents p/q with base^p = x^q.
    for q in 1..=6_i32 {
        for p in -64..=64_i32 {
            if p != 0 && base.checked_pow(p) == x.checked_pow(q) && base.checked_pow(p).is_some() {
                return Rational::new(i128::from(p), i128::from(q));
            }
        }
    }
    None
}

fn binomial(n: i128, k: i128) -> Result<i128, EvaluationError> {
    if k < 0 || n < 0 || k > n {
        return Ok(0);
    }
    let k = k.min(n - k);
    let mut result: i128 = 1;
    for i in 0..k {
        // `result * (n - i)` is divisible by `i + 1`; dividing first keeps
        // every intermediate no larger than the coefficients themselves.
        // With their common factor taken out, `i + 1` shares none with
        // `n - i` and so divides `result`.
        let common = gcd(n - i, i + 1);
        let (factor, divisor) = ((n - i) / common, (i + 1) / common);
        result = (result / divisor)
            .checked_mul(factor)
            .ok_or(EvaluationError::Overflow)?;
    }
    Ok(result)
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}
