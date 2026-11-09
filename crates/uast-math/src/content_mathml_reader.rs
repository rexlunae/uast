//! Reading a meaning back from Strict Content MathML.

use uast_core::NodeId;
use uast_xml::{XmlDocument, XmlParser};

use crate::xml_meaning::{annotated, elements, is_rational, number, rational, symbol, variable};
use crate::{MathExpression, MathExpressionKind, Variable};

/// How deep elements may nest before reading stops, so the recursion is
/// bounded whatever the document.
const DEPTH_LIMIT: usize = 256;

/// Reads Strict Content MathML (MathML 3, chapter 4) into a meaning: the
/// markup [`ContentMathmlWriter`](crate::ContentMathmlWriter) writes, and the
/// same markup from elsewhere. `apply`, `bind` with `bvar`, `ci`, `cn`, `cs`,
/// `csymbol`, `cerror` and `semantics` are read; `cn` may be a whole or a
/// decimal number, or `type="rational"` with a `sep`.
///
/// Reading is total: a part that cannot be read (an unknown element or
/// symbol, a malformed number, XML that is not well-formed) is an error in
/// the meaning, and the rest is still read.
///
/// ```
/// use uast_math::ContentMathmlReader;
///
/// let meaning = ContentMathmlReader::read(
///     "<math><apply><csymbol cd=\"arith1\">power</csymbol><ci>x</ci><cn>2</cn></apply></math>",
/// );
/// assert_eq!(meaning.to_string(), "power(x, 2)");
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ContentMathmlReader;

impl ContentMathmlReader {
    /// The meaning of a Content MathML document, whose root is `math` or one
    /// content element.
    pub fn read(source: &str) -> MathExpression {
        let document = match XmlParser::read(source) {
            Ok(document) => document,
            Err(error) => return MathExpression::error(format!("not well-formed XML: {error}")),
        };
        let root = document.root_element();
        if document.local_name(root) == Some("math") {
            return match elements(&document, root).as_deref() {
                Ok([only]) => element(&document, *only, 0),
                Ok(_) => MathExpression::error("math holds one content element"),
                Err(error) => MathExpression::error(error.clone()),
            };
        }
        element(&document, root, 0)
    }
}

/// One content element's meaning.
fn element(document: &XmlDocument<'_>, id: NodeId, depth: usize) -> MathExpression {
    if depth > DEPTH_LIMIT {
        return MathExpression::error("elements nest too deeply");
    }
    let name = document.local_name(id).unwrap_or("");
    let text = || document.text(id);
    match name {
        "ci" => MathExpression::variable(variable(&text())),
        "cn" => cn(document, id),
        "cs" => MathExpression::new(MathExpressionKind::Text(text()), None),
        "csymbol" => {
            let dictionary = document.attribute_value(id, "cd").unwrap_or_default();
            symbol(&dictionary, &text())
        }
        "apply" => match children(document, id) {
            Ok(children) => match children.split_first() {
                Some((&head, arguments)) => {
                    let arguments: Vec<_> = arguments
                        .iter()
                        .map(|&argument| element(document, argument, depth + 1))
                        .collect();
                    if is_rational_symbol(document, head) {
                        return rational(&arguments);
                    }
                    MathExpression::apply_to(element(document, head, depth + 1), arguments)
                }
                None => MathExpression::error("apply with nothing to apply"),
            },
            Err(error) => error,
        },
        "bind" => bind(document, id, depth),
        "cerror" => {
            let message = children(document, id)
                .ok()
                .and_then(|children| {
                    children
                        .into_iter()
                        .find(|&child| document.local_name(child) == Some("cs"))
                })
                .map_or_else(|| "an error".to_string(), |cs| document.text(cs));
            MathExpression::error(message)
        }
        "semantics" => {
            if let Some(variable) = annotated_variable(document, id) {
                return MathExpression::variable(variable);
            }
            match children(document, id) {
                Ok(children) => match children.first() {
                    Some(&first) => element(document, first, depth + 1),
                    None => MathExpression::error("semantics with nothing in it"),
                },
                Err(error) => error,
            }
        }
        _ => MathExpression::error(format!("{name} is not Strict Content MathML")),
    }
}

/// The child elements, or the error that text between them is.
fn children(document: &XmlDocument<'_>, id: NodeId) -> Result<Vec<NodeId>, MathExpression> {
    elements(document, id).map_err(MathExpression::error)
}

fn is_rational_symbol(document: &XmlDocument<'_>, id: NodeId) -> bool {
    document.local_name(id) == Some("csymbol")
        && is_rational(
            &document.attribute_value(id, "cd").unwrap_or_default(),
            &document.text(id),
        )
}

/// `cn`: a whole or decimal number, or `type="rational"` with `<sep/>`
/// between its numerator and denominator.
fn cn(document: &XmlDocument<'_>, id: NodeId) -> MathExpression {
    let kind = document.attribute_value(id, "type");
    if kind.as_deref().map(str::trim) == Some("rational") {
        let parts: Vec<String> = text_around_sep(document, id);
        let [numerator, denominator] = parts.as_slice() else {
            return MathExpression::error("a rational cn holds two numbers around sep");
        };
        return match (number(numerator), number(denominator)) {
            (Some(numerator), Some(denominator)) => rational(&[
                MathExpression::number(numerator),
                MathExpression::number(denominator),
            ]),
            _ => MathExpression::error("a rational cn holds two numbers around sep"),
        };
    }
    if !document.child_elements(id).is_empty() {
        return MathExpression::error("a cn holds only a number");
    }
    let text = document.text(id);
    match number(&text) {
        Some(value) => MathExpression::number(value),
        None => MathExpression::error(format!("{:?} is not a number", text.trim())),
    }
}

/// The text of `cn` split at its `sep` elements.
fn text_around_sep(document: &XmlDocument<'_>, id: NodeId) -> Vec<String> {
    let mut parts = vec![String::new()];
    for &child in &document.tree().node(id).children {
        match document.kind(child) {
            Some(uast_core::XmlNode::Element) if document.local_name(child) == Some("sep") => {
                parts.push(String::new());
            }
            // Any other element makes the number unreadable.
            Some(uast_core::XmlNode::Element) => return Vec::new(),
            Some(uast_core::XmlNode::Text | uast_core::XmlNode::CData) => {
                if let Some(last) = parts.last_mut() {
                    last.push_str(&document.value(child));
                }
            }
            _ => {}
        }
    }
    parts
}

/// `bind`: a binder symbol, its `bvar`s, and the body.
fn bind(document: &XmlDocument<'_>, id: NodeId, depth: usize) -> MathExpression {
    let children = match children(document, id) {
        Ok(children) => children,
        Err(error) => return error,
    };
    let [binder, rest @ .., body] = children.as_slice() else {
        return MathExpression::error("bind takes a binder, bound variables and a body");
    };
    let binder = element(document, *binder, depth + 1);
    let MathExpressionKind::Symbol(binder) = binder.kind() else {
        return MathExpression::error("bind's binder is not a symbol");
    };
    let mut variables = Vec::new();
    for &bvar in rest {
        let inner = document.child_elements(bvar);
        let bound = match (document.local_name(bvar), inner.as_slice()) {
            (Some("bvar"), [ci]) if document.local_name(*ci) == Some("ci") => {
                Some(variable(&document.text(*ci)))
            }
            (Some("bvar"), [semantics]) => annotated_variable(document, *semantics),
            _ => None,
        };
        match bound {
            Some(bound) => variables.push(bound),
            None => return MathExpression::error("bind's variables are each a bvar holding a ci"),
        }
    }
    MathExpression::bind(*binder, variables, element(document, *body, depth + 1))
}

/// `semantics` around a `ci` with an annotation keyed by `uast1.mathvariant`:
/// a variable whose style its name cannot carry, as the writer writes it.
fn annotated_variable(document: &XmlDocument<'_>, id: NodeId) -> Option<Variable> {
    if document.local_name(id) != Some("semantics") {
        return None;
    }
    let children = document.child_elements(id);
    let (&ci, annotations) = children.split_first()?;
    if document.local_name(ci) != Some("ci") {
        return None;
    }
    annotations.iter().find_map(|&annotation| {
        let key = |name| {
            document
                .attribute_value(annotation, name)
                .unwrap_or_default()
        };
        (document.local_name(annotation) == Some("annotation")
            && key("cd").trim() == "uast1"
            && key("name").trim() == "mathvariant")
            .then(|| annotated(&document.text(ci), &document.text(annotation)))
            .flatten()
    })
}
