//! Reading a formula's meaning from its layout.
//!
//! Each `Row` is turned into a sequence of terms (operands, operators, big
//! operators with their limits, function names, differentials and derivative
//! operators) and parsed by precedence. Structures are read by what they are:
//! a `Fraction` divides (or differentiates, when it is `d/dx`), a superscript
//! powers (or primes, transposes, inverts), a subscript indexes, a big operator
//! binds its index over its body, an integral binds the variable its
//! differential names, a relation chain is the conjunction of its links, and
//! brackets are grouping, tuples, intervals, sets, absolute values, norms,
//! floors and ceilings by their shape. Every choice between readings is
//! recorded as an [`Ambiguity`].

use uast_core::{MathNode, MathVariant, NodeId, Rational, Tree};

use crate::{
    Ambiguity, Conventions, LatexSymbol, MathExpression, MathExpressionKind, MathSymbol,
    SymbolRole, Variable,
};

mod connective;
mod lowering;
mod operand;
mod term;
mod term_parser;

use connective::Connective;
use lowering::Lowering;
use operand::Operand;
use term::Term;
use term_parser::TermParser;

/// Reads the formula of `tree` into its meaning.
pub(crate) fn interpret(
    tree: &Tree,
    conventions: &Conventions,
) -> (MathExpression, Vec<Ambiguity>) {
    let mut lowering = Lowering {
        tree,
        conventions,
        ambiguities: Vec::new(),
        bound: Vec::new(),
        style: None,
    };
    let expression = match tree.body() {
        Some(body) => formula(&mut lowering, body),
        None => MathExpression::error("not a math formula"),
    };
    (expression, lowering.ambiguities)
}

/// Reads the formula at `node` of `tree`, which may be embedded in another
/// language's tree (a sentence), into its meaning.
pub(crate) fn interpret_at(
    tree: &Tree,
    node: NodeId,
    conventions: &Conventions,
) -> (MathExpression, Vec<Ambiguity>) {
    let mut lowering = Lowering {
        tree,
        conventions,
        ambiguities: Vec::new(),
        bound: Vec::new(),
        style: None,
    };
    let expression = formula(&mut lowering, node);
    (expression, lowering.ambiguities)
}

fn formula(lowering: &mut Lowering<'_>, node: NodeId) -> MathExpression {
    match lowering.tree.try_node(node) {
        Some(found) if MathNode::from_type(found.node_type) == Some(MathNode::Formula) => {
            lowering.node(node)
        }
        _ => MathExpression::error("not a math formula"),
    }
}

// Binding powers, lowest first.
const SEPARATOR: u8 = 1;
const EQUIVALENCE: u8 = 2;
const IMPLICATION: u8 = 3;
const DISJUNCTION: u8 = 4;
const CONJUNCTION: u8 = 5;
const RELATION: u8 = 6;
const UNION: u8 = 7;
const INTERSECTION: u8 = 8;
const ADDITION: u8 = 9;
const MULTIPLICATION: u8 = 10;
const JUXTAPOSITION: u8 = 11;
const POSTFIX: u8 = 13;

fn operand(
    expression: MathExpression,
    node: NodeId,
    arguments: Option<Vec<MathExpression>>,
) -> Term {
    Term::Operand(Operand {
        expression,
        node,
        arguments,
    })
}

/// A variable, with the default styles of a letter (italic, or upright for a
/// name) not counted as part of its identity.
fn variable(name: &str, variant: Option<MathVariant>) -> Variable {
    let variant =
        variant.filter(|variant| !matches!(variant, MathVariant::Italic | MathVariant::Normal));
    Variable::styled(name, variant)
}

/// The rational a numeral writes.
fn decimal(value: &str) -> Option<Rational> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let digits = format!("{whole}{fraction}");
    let numerator: i128 = digits.parse().ok()?;
    let denominator = 10i128.checked_pow(fraction.len() as u32)?;
    Rational::new(numerator, denominator)
}

fn is_minus_one(expression: &MathExpression) -> bool {
    expression.head_symbol() == Some(MathSymbol::UnaryMinus)
        && matches!(
            expression.arguments(),
            [one] if matches!(one.kind(), MathExpressionKind::Number(n) if *n == Rational::ONE)
        )
}

fn is_integral(symbol: MathSymbol) -> bool {
    matches!(symbol, MathSymbol::Int | MathSymbol::DefInt)
}

fn is_opening(value: &str) -> bool {
    matches!(value, "(" | "[" | "{" | "⟨" | "⌊" | "⌈")
}

fn is_closing(value: &str) -> bool {
    matches!(value, ")" | "]" | "}" | "⟩" | "⌋" | "⌉")
}

/// A big operator's symbol.
fn big_symbol(value: &str) -> Option<MathSymbol> {
    Some(match value {
        "∑" | "⅀" => MathSymbol::Sum,
        "∏" => MathSymbol::Product,
        "∫" | "∬" | "∭" | "∮" | "∯" | "∰" | "⨌" => MathSymbol::Int,
        "⋃" => MathSymbol::Union,
        "⋂" => MathSymbol::Intersect,
        "⨁" => MathSymbol::DirectSum,
        "⨂" => MathSymbol::TensorProduct,
        "⋁" => MathSymbol::Or,
        "⋀" => MathSymbol::And,
        _ => return None,
    })
}

/// The symbol of a function name that takes limits.
fn limit_symbol(value: &str) -> Option<MathSymbol> {
    Some(match value {
        "lim" => MathSymbol::Limit,
        "max" => MathSymbol::Max,
        "min" => MathSymbol::Min,
        "sup" => MathSymbol::Supremum,
        "inf" => MathSymbol::Infimum,
        "limsup" => MathSymbol::LimSup,
        "liminf" => MathSymbol::LimInf,
        _ => return None,
    })
}

/// The symbol a known function name means.
fn function_symbol(value: &str) -> Option<MathSymbol> {
    let symbol = LatexSymbol::lookup(value)?;
    if !matches!(
        symbol.role(),
        SymbolRole::Function | SymbolRole::LimitFunction
    ) {
        return None;
    }
    Some(match value {
        "sin" => MathSymbol::Sin,
        "cos" => MathSymbol::Cos,
        "tan" => MathSymbol::Tan,
        "cot" => MathSymbol::Cot,
        "sec" => MathSymbol::Sec,
        "csc" => MathSymbol::Csc,
        "arcsin" => MathSymbol::Arcsin,
        "arccos" => MathSymbol::Arccos,
        "arctan" => MathSymbol::Arctan,
        "arccot" => MathSymbol::Arccot,
        "arcsec" => MathSymbol::Arcsec,
        "arccsc" => MathSymbol::Arccsc,
        "sinh" => MathSymbol::Sinh,
        "cosh" => MathSymbol::Cosh,
        "tanh" => MathSymbol::Tanh,
        "coth" => MathSymbol::Coth,
        "sech" => MathSymbol::Sech,
        "csch" => MathSymbol::Csch,
        "exp" => MathSymbol::Exp,
        "ln" => MathSymbol::Ln,
        "log" | "lg" => MathSymbol::Log,
        "det" => MathSymbol::Determinant,
        "gcd" => MathSymbol::Gcd,
        "lcm" => MathSymbol::Lcm,
        "max" => MathSymbol::Max,
        "min" => MathSymbol::Min,
        "sup" => MathSymbol::Supremum,
        "inf" => MathSymbol::Infimum,
        "lim" => MathSymbol::Limit,
        "limsup" => MathSymbol::LimSup,
        "liminf" => MathSymbol::LimInf,
        "arg" => MathSymbol::Argument,
        "sgn" => MathSymbol::Sign,
        "tr" | "Tr" => MathSymbol::Trace,
        "rank" => MathSymbol::Rank,
        "dim" => MathSymbol::Dimension,
        "ker" => MathSymbol::Kernel,
        "deg" => MathSymbol::Degree,
        "Pr" => MathSymbol::Probability,
        _ => return None,
    })
}

/// The function a function's inverse is, when it has a name of its own.
fn inverse_function(symbol: MathSymbol) -> Option<MathSymbol> {
    Some(match symbol {
        MathSymbol::Sin => MathSymbol::Arcsin,
        MathSymbol::Cos => MathSymbol::Arccos,
        MathSymbol::Tan => MathSymbol::Arctan,
        MathSymbol::Cot => MathSymbol::Arccot,
        MathSymbol::Sec => MathSymbol::Arcsec,
        MathSymbol::Csc => MathSymbol::Arccsc,
        MathSymbol::Exp => MathSymbol::Ln,
        _ => return None,
    })
}

/// The relation an operator means.
fn relation(value: &str) -> Option<MathSymbol> {
    Some(match value {
        "=" => MathSymbol::Eq,
        "≠" => MathSymbol::Neq,
        "<" => MathSymbol::Lt,
        ">" => MathSymbol::Gt,
        "≤" | "⩽" | "≦" => MathSymbol::Leq,
        "≥" | "⩾" | "≧" => MathSymbol::Geq,
        "≈" => MathSymbol::Approx,
        "≡" => MathSymbol::Identical,
        "∼" => MathSymbol::Similar,
        "≅" => MathSymbol::Congruent,
        "∝" => MathSymbol::Proportional,
        "≔" | "≝" | "≜" => MathSymbol::Defined,
        "≪" => MathSymbol::MuchLess,
        "≫" => MathSymbol::MuchGreater,
        "∈" => MathSymbol::In,
        "∉" => MathSymbol::NotIn,
        "⊆" => MathSymbol::Subset,
        "⊂" => MathSymbol::ProperSubset,
        "⊈" => MathSymbol::NotSubset,
        "⊄" => MathSymbol::NotProperSubset,
        "⊇" => MathSymbol::Superset,
        "⊃" => MathSymbol::ProperSuperset,
        "∣" => MathSymbol::Divides,
        "∤" => MathSymbol::NotDivides,
        "→" | "⟶" => MathSymbol::Arrow,
        "↦" | "⟼" => MathSymbol::MapsTo,
        "⊥" => MathSymbol::Perpendicular,
        "∥" => MathSymbol::Parallel,
        "⊢" => MathSymbol::Entails,
        "⊨" => MathSymbol::Models,
        _ => return None,
    })
}

/// An infix operator that is not a relation: its binding power and symbol.
fn infix(value: &str) -> Option<(u8, MathSymbol)> {
    Some(match value {
        "⇔" | "⟺" | "↔" | "iff" => (EQUIVALENCE, MathSymbol::Equivalent),
        "⇒" | "⟹" | "implies" => (IMPLICATION, MathSymbol::Implies),
        "∨" | "or" => (DISJUNCTION, MathSymbol::Or),
        "∧" | "and" => (CONJUNCTION, MathSymbol::And),
        "∪" | "∖" | "⊕" => (
            UNION,
            match value {
                "∪" => MathSymbol::Union,
                "∖" => MathSymbol::SetDiff,
                _ => MathSymbol::DirectSum,
            },
        ),
        "∩" => (INTERSECTION, MathSymbol::Intersect),
        "+" => (ADDITION, MathSymbol::Plus),
        "-" | "−" => (ADDITION, MathSymbol::Minus),
        "±" => (ADDITION, MathSymbol::PlusMinus),
        "∓" => (ADDITION, MathSymbol::MinusPlus),
        "×" | "·" | "⋅" | "∗" | "*" => (MULTIPLICATION, MathSymbol::Times),
        "÷" | "/" | "∕" => (MULTIPLICATION, MathSymbol::Divide),
        "∘" => (MULTIPLICATION, MathSymbol::Compose),
        "⊗" => (MULTIPLICATION, MathSymbol::TensorProduct),
        "mod" => (MULTIPLICATION, MathSymbol::Remainder),
        _ => return None,
    })
}

fn connective(value: &str) -> Option<Connective> {
    match value {
        "," | ";" | "if" | "for" | "when" | "where" | "with" | "for all" | "such that" | "s.t." => {
            Some(Connective::Separator)
        }
        "and" | "or" | "not" | "iff" | "implies" => Some(Connective::Logical),
        _ => None,
    }
}

/// A symbol for an operator standing alone (`(+)`, a script `⁺`).
fn symbol_of_operator(value: &str) -> Option<MathSymbol> {
    relation(value)
        .or_else(|| infix(value).map(|(_, symbol)| symbol))
        .or_else(|| {
            Some(match value {
                "¬" => MathSymbol::Not,
                "∀" => MathSymbol::Forall,
                "∃" => MathSymbol::Exists,
                "∞" => MathSymbol::Infinity,
                "∅" => MathSymbol::EmptySet,
                "∂" => MathSymbol::Partial,
                "∇" => MathSymbol::Gradient,
                "∴" => MathSymbol::Therefore,
                "∵" => MathSymbol::Because,
                "!" => MathSymbol::Factorial,
                _ => return None,
            })
        })
}

/// `a op b`, flattening a sum or product into one application.
fn combine(symbol: MathSymbol, left: MathExpression, right: MathExpression) -> MathExpression {
    if matches!(
        symbol,
        MathSymbol::Plus | MathSymbol::Times | MathSymbol::And | MathSymbol::Or
    ) && left.head_symbol() == Some(symbol)
        && !left.arguments().is_empty()
        && matches!(left.kind(), MathExpressionKind::Apply { .. })
    {
        let mut arguments = left.arguments().to_vec();
        arguments.push(right);
        let source = left.source();
        let combined = MathExpression::apply(symbol, arguments);
        return match source {
            Some(source) => combined.at(source),
            None => combined,
        };
    }
    MathExpression::apply(symbol, vec![left, right])
}

/// The variable a binding clause binds and the domain it names: `x` binds x;
/// `x ∈ S` binds x over S.
fn binding_clause(clause: &MathExpression) -> Option<(Variable, Option<MathExpression>)> {
    if let Some(variable) = clause.as_variable() {
        return Some((variable.clone(), None));
    }
    match (clause.head_symbol(), clause.arguments()) {
        (Some(MathSymbol::In), [element, domain]) => {
            Some((element.as_variable()?.clone(), Some(domain.clone())))
        }
        _ => None,
    }
}

/// The variable a quantifier binds and the condition its clause puts on it:
/// `x` binds x; `x ∈ S` and `ε > 0` bind the variable on the left under the
/// whole clause.
fn quantified(clause: &MathExpression) -> Option<(Variable, Option<MathExpression>)> {
    if let Some(variable) = clause.as_variable() {
        return Some((variable.clone(), None));
    }
    let first = clause.arguments().first()?;
    let variable = first.as_variable()?.clone();
    Some((variable, Some(clause.clone())))
}

/// The first variable that occurs in an expression.
fn first_variable(expression: &MathExpression) -> Option<Variable> {
    match expression.kind() {
        MathExpressionKind::Variable(variable) => Some(variable.clone()),
        MathExpressionKind::Apply { arguments, .. } => arguments.iter().find_map(first_variable),
        _ => None,
    }
}

/// The point a limit approaches and from which side: `a⁺` is from above.
fn approach_of(point: &MathExpression) -> (MathExpression, MathSymbol) {
    if point.head_symbol() == Some(MathSymbol::Power)
        && let [base, side] = point.arguments()
    {
        match side.kind() {
            MathExpressionKind::Symbol(MathSymbol::Plus) => {
                return (base.clone(), MathSymbol::Above);
            }
            MathExpressionKind::Symbol(MathSymbol::Minus | MathSymbol::UnaryMinus) => {
                return (base.clone(), MathSymbol::Below);
            }
            _ => {}
        }
    }
    (point.clone(), MathSymbol::BothSides)
}

/// The derivative of `body` with respect to `variable`, `order` times.
fn derivative(
    variable: Variable,
    order: u32,
    partial: bool,
    body: MathExpression,
) -> MathExpression {
    let symbol = if partial {
        MathSymbol::PartialDiff
    } else {
        MathSymbol::Diff
    };
    let mut expression = body;
    for _ in 0..order.max(1) {
        expression = MathExpression::apply(
            symbol,
            vec![MathExpression::bind(
                MathSymbol::Lambda,
                vec![variable.clone()],
                expression,
            )],
        );
    }
    expression
}

/// The combining mark that writes an accent on a letter.
fn combining(accent: &str) -> Option<char> {
    Some(match accent {
        "^" | "ˆ" => '\u{0302}',
        "¯" | "‾" => '\u{0304}',
        "→" | "⃗" => '\u{20D7}',
        "˙" => '\u{0307}',
        "¨" => '\u{0308}',
        "˜" | "~" => '\u{0303}',
        "ˇ" => '\u{030C}',
        "˘" => '\u{0306}',
        "´" => '\u{0301}',
        "`" => '\u{0300}',
        "˚" => '\u{030A}',
        "_" => '\u{0332}',
        _ => return None,
    })
}
