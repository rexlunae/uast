//! Reading pragmatic Content MathML: the operator elements, qualifiers and
//! containers that MathML 3 §4.6 rewrites into Strict Content MathML, as
//! SBML, CellML and most other tools write it.

use uast_core::{Decimal, NodeId};
use uast_xml::XmlDocument;

use crate::content_mathml_reader::element;
use crate::xml_meaning::{elements, variable};
use crate::{MathExpression, MathSymbol, Variable};

/// The elements that qualify an `apply` instead of being its arguments.
const QUALIFIERS: [&str; 8] = [
    "bvar",
    "degree",
    "logbase",
    "lowlimit",
    "uplimit",
    "interval",
    "condition",
    "domainofapplication",
];

/// The symbol a pragmatic operator element stands for, `<times/>` for
/// `arith1.times`.
pub(crate) fn operator(name: &str) -> Option<MathSymbol> {
    let renamed = match name {
        "exponentiale" => "e",
        "imaginaryi" => "i",
        "rem" => "remainder",
        "card" => "size",
        "compose" => "left_compose",
        "naturalnumbers" => "N",
        "integers" => "Z",
        "rationals" => "Q",
        "reals" => "R",
        "complexes" => "C",
        "primes" => "P",
        // Qualifiers and the uast1 symbols that share a name with one are
        // not operators.
        "degree" | "interval" => return None,
        other => other,
    };
    MathSymbol::ALL
        .into_iter()
        .find(|symbol| symbol.name() == renamed && symbol.dictionary() != "uast1")
}

/// Whether an element name is a qualifier of an `apply`.
pub(crate) fn is_qualifier(name: &str) -> bool {
    QUALIFIERS.contains(&name)
}

/// Whether an element is an empty pragmatic operator such as `<plus/>`.
pub(crate) fn is_operator(document: &XmlDocument<'_>, id: NodeId) -> bool {
    document.child_elements(id).is_empty()
        && document
            .local_name(id)
            .is_some_and(|name| operator(name).is_some())
}

/// The meaning of a pragmatic element that is not an `apply`: an operator
/// standing alone, a `lambda`, a `piecewise`, an `interval` or a container.
pub(crate) fn pragmatic(document: &XmlDocument<'_>, id: NodeId, depth: usize) -> MathExpression {
    let name = document.local_name(id).unwrap_or("");
    let children = match elements(document, id) {
        Ok(children) => children,
        Err(error) => return MathExpression::error(error),
    };
    match name {
        "lambda" => {
            let (variables, rest) = match bound(document, &children) {
                Ok(split) => split,
                Err(error) => return error,
            };
            match rest.as_slice() {
                [body] => MathExpression::bind(
                    MathSymbol::Lambda,
                    variables,
                    element(document, *body, depth + 1),
                ),
                _ => MathExpression::error("lambda takes bound variables and one body"),
            }
        }
        "piecewise" => {
            let mut pieces = Vec::with_capacity(children.len());
            for child in children {
                let parts: Vec<_> = document
                    .child_elements(child)
                    .into_iter()
                    .map(|part| element(document, part, depth + 1))
                    .collect();
                let piece = match (document.local_name(child), parts.len()) {
                    (Some("piece"), 2) => MathExpression::apply(MathSymbol::Piece, parts),
                    (Some("otherwise"), 1) => MathExpression::apply(MathSymbol::Otherwise, parts),
                    _ => {
                        return MathExpression::error(
                            "piecewise holds pieces of a value and a condition, and an otherwise",
                        );
                    }
                };
                pieces.push(piece);
            }
            MathExpression::apply(MathSymbol::Piecewise, pieces)
        }
        "interval" => {
            let ends = arguments(document, &children, depth);
            let closure = document.attribute_value(id, "closure");
            let symbol = match closure.as_deref().map(str::trim) {
                None | Some("closed") => MathSymbol::IntervalCc,
                Some("open") => MathSymbol::IntervalOo,
                Some("open-closed") => MathSymbol::IntervalOc,
                Some("closed-open") => MathSymbol::IntervalCo,
                Some(other) => {
                    return MathExpression::error(format!("an interval closure {other}"));
                }
            };
            MathExpression::apply(symbol, ends)
        }
        "vector" | "matrix" | "matrixrow" | "set" | "list" => {
            let symbol = operator(name).expect("a container symbol");
            MathExpression::apply(symbol, arguments(document, &children, depth))
        }
        _ if children.is_empty() => match operator(name) {
            Some(symbol) => MathExpression::symbol(symbol),
            None => {
                MathExpression::error(format!("{name} is not Content MathML this reader knows"))
            }
        },
        _ => MathExpression::error(format!("{name} is not Content MathML this reader knows")),
    }
}

fn arguments(document: &XmlDocument<'_>, children: &[NodeId], depth: usize) -> Vec<MathExpression> {
    children
        .iter()
        .map(|&child| element(document, child, depth + 1))
        .collect()
}

/// The leading `bvar`s' variables, and the elements after them.
fn bound(
    document: &XmlDocument<'_>,
    children: &[NodeId],
) -> Result<(Vec<Variable>, Vec<NodeId>), MathExpression> {
    let mut variables = Vec::new();
    let mut rest = Vec::new();
    for &child in children {
        if document.local_name(child) == Some("bvar") {
            variables.push(bvar(document, child)?);
        } else {
            rest.push(child);
        }
    }
    Ok((variables, rest))
}

/// The variable a `bvar` binds; a `degree` beside its `ci` is read by the
/// `apply` it qualifies.
fn bvar(document: &XmlDocument<'_>, id: NodeId) -> Result<Variable, MathExpression> {
    document
        .child_elements(id)
        .into_iter()
        .find(|&child| document.local_name(child) == Some("ci"))
        .map(|ci| variable(&document.text(ci)))
        .ok_or_else(|| MathExpression::error("a bvar holds a ci"))
}

/// A `degree` inside a `bvar`, as differentiation states its order.
fn bvar_degree(document: &XmlDocument<'_>, id: NodeId) -> Option<NodeId> {
    document
        .child_elements(id)
        .into_iter()
        .find(|&child| document.local_name(child) == Some("degree"))
}

/// What a qualifier holds: its one child element.
fn qualifier(document: &XmlDocument<'_>, id: NodeId, depth: usize) -> MathExpression {
    match document.child_elements(id).as_slice() {
        [only] => element(document, *only, depth + 1),
        _ => MathExpression::error("a qualifier holds one element"),
    }
}

/// An `apply` whose head is a pragmatic operator or which has qualifiers.
pub(crate) fn apply(
    document: &XmlDocument<'_>,
    head: NodeId,
    rest: &[NodeId],
    depth: usize,
) -> MathExpression {
    let name = document.local_name(head).unwrap_or("");
    let mut variables = Vec::new();
    let mut orders = Vec::new();
    let found = |key: &str| -> Option<MathExpression> {
        rest.iter()
            .find(|&&child| document.local_name(child) == Some(key))
            .map(|&child| qualifier(document, child, depth))
    };
    let degree = found("degree");
    let logbase = found("logbase");
    let lowlimit = found("lowlimit");
    let uplimit = found("uplimit");
    let condition = found("condition");
    let interval = rest
        .iter()
        .find(|&&child| document.local_name(child) == Some("interval"))
        .map(|&child| pragmatic(document, child, depth + 1));
    let mut operands = Vec::new();
    for &child in rest {
        match document.local_name(child) {
            Some("bvar") => match bvar(document, child) {
                Ok(bound) => {
                    orders.push(
                        bvar_degree(document, child)
                            .map(|degree| qualifier(document, degree, depth)),
                    );
                    variables.push(bound);
                }
                Err(error) => return error,
            },
            Some(local) if QUALIFIERS.contains(&local) => {}
            _ => operands.push(element(document, child, depth + 1)),
        }
    }

    let head_meaning = element(document, head, depth + 1);
    let Some(symbol) = head_meaning
        .head_symbol()
        .filter(|_| is_operator(document, head))
    else {
        if variables.is_empty() {
            return MathExpression::apply_to(head_meaning, operands);
        }
        return MathExpression::error(format!("{name} does not bind variables"));
    };

    if variables.is_empty() {
        return match (symbol, operands.len()) {
            (MathSymbol::Minus, 1) => MathExpression::apply(MathSymbol::UnaryMinus, operands),
            (MathSymbol::Root, 1) => {
                let index = degree.unwrap_or_else(|| whole(2));
                operands.push(index);
                MathExpression::apply(MathSymbol::Root, operands)
            }
            (MathSymbol::Log, 1) => {
                let base = logbase.unwrap_or_else(|| whole(10));
                operands.insert(0, base);
                MathExpression::apply(MathSymbol::Log, operands)
            }
            _ => MathExpression::apply(symbol, operands),
        };
    }

    let Some(body) = operands.pop().filter(|_| operands.is_empty()) else {
        return MathExpression::error(format!("{name} with bound variables takes one body"));
    };
    let function = |body| MathExpression::bind(MathSymbol::Lambda, variables.clone(), body);
    let arguments: Vec<_> = variables
        .iter()
        .cloned()
        .map(MathExpression::variable)
        .collect();
    match symbol {
        // The derivative is a function, applied at the bound variable.
        // The derivative is a function, applied at the bound variable; a
        // higher one states its order beside the function.
        MathSymbol::Diff | MathSymbol::PartialDiff => {
            let order = orders.into_iter().flatten().next().or(degree);
            let mut parts = vec![function(body)];
            parts.extend(order);
            MathExpression::apply_to(MathExpression::apply(symbol, parts), arguments)
        }
        MathSymbol::Int => match (lowlimit, uplimit, interval) {
            (Some(low), Some(high), _) => MathExpression::apply(
                MathSymbol::DefInt,
                vec![
                    MathExpression::apply(MathSymbol::IntervalCc, vec![low, high]),
                    function(body),
                ],
            ),
            (_, _, Some(range)) => {
                MathExpression::apply(MathSymbol::DefInt, vec![range, function(body)])
            }
            _ => MathExpression::apply(MathSymbol::Int, vec![function(body)]),
        },
        MathSymbol::Sum | MathSymbol::Product => {
            let range = match (lowlimit, uplimit, interval) {
                (Some(low), Some(high), _) => {
                    MathExpression::apply(MathSymbol::IntegerInterval, vec![low, high])
                }
                (_, _, Some(range)) => range,
                _ => return MathExpression::error(format!("{name} needs limits")),
            };
            MathExpression::apply(symbol, vec![range, function(body)])
        }
        MathSymbol::Limit => match lowlimit {
            Some(point) => MathExpression::apply(
                MathSymbol::Limit,
                vec![
                    point,
                    MathExpression::symbol(MathSymbol::BothSides),
                    function(body),
                ],
            ),
            None => MathExpression::error("limit needs a lowlimit"),
        },
        MathSymbol::Forall | MathSymbol::Exists => {
            let body = match condition {
                Some(condition) if symbol == MathSymbol::Forall => {
                    MathExpression::apply(MathSymbol::Implies, vec![condition, body])
                }
                Some(condition) => MathExpression::apply(MathSymbol::And, vec![condition, body]),
                None => body,
            };
            MathExpression::bind(symbol, variables, body)
        }
        _ => MathExpression::bind(symbol, variables, body),
    }
}

fn whole(value: i128) -> MathExpression {
    MathExpression::number(uast_core::Rational::from_integer(value))
}

/// A `cn`'s number in pragmatic form: `type` `integer`, `real`, `double`
/// or `e-notation`, with a decimal exponent where the text has one.
pub(crate) fn number(document: &XmlDocument<'_>, id: NodeId, parts: &[String]) -> MathExpression {
    let kind = document.attribute_value(id, "type");
    if let Some(base) = document.attribute_value(id, "base")
        && base.trim() != "10"
    {
        return MathExpression::error(format!("a cn in base {}", base.trim()));
    }
    let text = match (kind.as_deref().map(str::trim), parts) {
        (Some("e-notation"), [mantissa, exponent]) => {
            format!("{}e{}", mantissa.trim(), exponent.trim())
        }
        (Some("e-notation"), _) => {
            return MathExpression::error("an e-notation cn holds two numbers around sep");
        }
        (_, [text]) => text.trim().to_string(),
        _ => return MathExpression::error("a cn holds only a number"),
    };
    match text.as_str() {
        "INF" | "Infinity" | "inf" => return MathExpression::symbol(MathSymbol::Infinity),
        "-INF" | "-Infinity" | "-inf" => {
            return MathExpression::apply(
                MathSymbol::UnaryMinus,
                vec![MathExpression::symbol(MathSymbol::Infinity)],
            );
        }
        _ => {}
    }
    // A plain decimal reads exactly however long it is; one with an
    // exponent reads while its value fits.
    let value = crate::xml_meaning::number(&text)
        .or_else(|| text.parse::<Decimal>().ok().and_then(Decimal::to_rational));
    match value {
        Some(value) => MathExpression::number(value),
        None => MathExpression::error(format!("{text:?} is not a number")),
    }
}
