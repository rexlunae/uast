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
        "set" | "list"
            if children
                .iter()
                .any(|&child| document.local_name(child) == Some("bvar")) =>
        {
            builder(document, name, &children, depth)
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

/// A set or list given by a rule, `{x | x > 0}` or `{x² | x ∈ D}`: the
/// domain, narrowed by any `condition` (MathML 3 §4.6.5), and mapped through
/// the body when the body is more than the bound variable. A set with a
/// condition and no domain is `set_of[x](condition)`, the values that
/// satisfy it. A list keeps its order with `list1`'s `suchthat` and `map`,
/// and needs a domain to draw its elements from in order.
fn builder(
    document: &XmlDocument<'_>,
    name: &str,
    children: &[NodeId],
    depth: usize,
) -> MathExpression {
    let list = name == "list";
    let mut variables = Vec::new();
    let (mut domain, mut condition, mut body) = (None, None, Vec::new());
    for &child in children {
        match document.local_name(child) {
            Some("bvar") => match bvar(document, child) {
                Ok(bound) => variables.push(bound),
                Err(error) => return error,
            },
            Some("condition") => condition = Some(qualifier(document, child, depth)),
            Some("domainofapplication") => domain = Some(qualifier(document, child, depth)),
            Some("interval") => domain = Some(pragmatic(document, child, depth + 1)),
            Some(local) if is_qualifier(local) => {
                return MathExpression::error(format!("a {name} given by a rule has no {local}"));
            }
            _ => body.push(element(document, child, depth + 1)),
        }
    }
    let function = |body| MathExpression::bind(MathSymbol::Lambda, variables.clone(), body);
    let (such_that, map) = if list {
        (MathSymbol::ListSuchThat, MathSymbol::ListMap)
    } else {
        (MathSymbol::SuchThat, MathSymbol::Map)
    };
    let range = match (domain, condition) {
        (Some(domain), Some(condition)) => {
            MathExpression::apply(such_that, vec![domain, function(condition)])
        }
        (Some(domain), None) => domain,
        (None, Some(condition)) if !list => {
            MathExpression::bind(MathSymbol::SetOf, variables.clone(), condition)
        }
        _ => {
            return MathExpression::error(format!(
                "a {name} given by a rule needs {}",
                if list {
                    "a domain"
                } else {
                    "a condition or a domain"
                }
            ));
        }
    };
    let identity = |expression: &MathExpression| match variables.as_slice() {
        [only] => *expression == MathExpression::variable(only.clone()),
        _ => false,
    };
    match body.as_slice() {
        // A list keeps saying it is a list, even of the domain's own elements.
        [] if list => MathExpression::apply(map, vec![function(variable_list(&variables)), range]),
        [only] if list => MathExpression::apply(map, vec![function(only.clone()), range]),
        [] => range,
        [only] if identity(only) => range,
        [only] => MathExpression::apply(map, vec![function(only.clone()), range]),
        _ => MathExpression::error(format!("a {name} given by a rule has one body")),
    }
}

/// The bound variables as an expression: the one variable, or their tuple.
fn variable_list(variables: &[Variable]) -> MathExpression {
    match variables {
        [only] => MathExpression::variable(only.clone()),
        _ => MathExpression::apply(
            MathSymbol::List,
            variables
                .iter()
                .cloned()
                .map(MathExpression::variable)
                .collect(),
        ),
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
    let domain = found("domainofapplication");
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
    // A `condition` narrows the domain to the elements that satisfy it,
    // `suchthat(domain, λx. condition)` (MathML 3 §4.6.5); an operator that
    // has a natural domain, the reals for an integral and the integers for a
    // sum or product, narrows that one when no domain is given.
    let restricted = |universe: Option<MathSymbol>| -> Option<MathExpression> {
        match (domain.clone(), condition.clone()) {
            (domain, Some(condition)) => {
                let mut parts: Vec<_> = domain
                    .or_else(|| universe.map(MathExpression::symbol))
                    .into_iter()
                    .collect();
                parts.push(function(condition));
                Some(MathExpression::apply(MathSymbol::SuchThat, parts))
            }
            (domain, None) => domain,
        }
    };
    match symbol {
        // A derivative is a function, applied at the bound variables. One
        // of a single variable states a higher order beside the function; a
        // mixed partial derivative states the order for each variable and
        // the total, the apply's own `degree` or else their sum.
        MathSymbol::PartialDiff if variables.len() > 1 => {
            let orders: Vec<_> = orders
                .into_iter()
                .map(|order| order.unwrap_or_else(|| whole(1)))
                .collect();
            let total = degree.unwrap_or_else(|| match orders.as_slice() {
                [only] => only.clone(),
                _ => MathExpression::apply(MathSymbol::Plus, orders.clone()),
            });
            MathExpression::apply_to(
                MathExpression::apply(
                    MathSymbol::PartialDiffDegree,
                    vec![
                        MathExpression::apply(MathSymbol::List, orders),
                        total,
                        function(body),
                    ],
                ),
                arguments,
            )
        }
        MathSymbol::Diff | MathSymbol::PartialDiff => {
            let order = orders.into_iter().flatten().next().or(degree);
            let mut parts = vec![function(body)];
            parts.extend(order);
            MathExpression::apply_to(MathExpression::apply(symbol, parts), arguments)
        }
        MathSymbol::Int => {
            let range = match (lowlimit, uplimit, interval) {
                (Some(low), Some(high), _) => Some(MathExpression::apply(
                    MathSymbol::IntervalCc,
                    vec![low, high],
                )),
                (_, _, Some(range)) => Some(range),
                _ => restricted(Some(MathSymbol::Reals)),
            };
            match range {
                Some(range) => {
                    MathExpression::apply(MathSymbol::DefInt, vec![range, function(body)])
                }
                None => MathExpression::apply(MathSymbol::Int, vec![function(body)]),
            }
        }
        MathSymbol::Sum | MathSymbol::Product => {
            let range = match (lowlimit, uplimit, interval) {
                (Some(low), Some(high), _) => {
                    MathExpression::apply(MathSymbol::IntegerInterval, vec![low, high])
                }
                (_, _, Some(range)) => range,
                _ => match restricted(Some(MathSymbol::Integers)) {
                    Some(range) => range,
                    None => return MathExpression::error(format!("{name} needs limits")),
                },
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
            // The domain and condition become a guard on the body: what
            // holds for all, holds when the guard does; what exists, exists
            // where the guard holds.
            // Each bound variable ranges over the domain.
            let membership = domain.map(|domain| {
                let mut each: Vec<_> = arguments
                    .iter()
                    .map(|bound| {
                        MathExpression::apply(MathSymbol::In, vec![bound.clone(), domain.clone()])
                    })
                    .collect();
                match each.len() {
                    1 => each.remove(0),
                    _ => MathExpression::apply(MathSymbol::And, each),
                }
            });
            let guard = match (membership, condition) {
                (Some(membership), Some(condition)) => Some(MathExpression::apply(
                    MathSymbol::And,
                    vec![membership, condition],
                )),
                (membership, condition) => membership.or(condition),
            };
            let body = match guard {
                Some(guard) if symbol == MathSymbol::Forall => {
                    MathExpression::apply(MathSymbol::Implies, vec![guard, body])
                }
                Some(guard) => MathExpression::apply(MathSymbol::And, vec![guard, body]),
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
