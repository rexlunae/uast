//! Reading a meaning back from OpenMath's XML encoding.

use uast_core::NodeId;
use uast_xml::{XmlDocument, XmlParser};

use crate::xml_meaning::{annotated, elements, is_rational, number, rational, symbol, variable};
use crate::{ContentDictionary, MathExpression, MathExpressionKind, Variable};

/// How deep elements may nest before reading stops, so the recursion is
/// bounded whatever the document.
const DEPTH_LIMIT: usize = 256;

/// Reads an OpenMath 2 object in the XML encoding into a meaning: the markup
/// [`OpenMathWriter`](crate::OpenMathWriter) writes, and the same markup from
/// elsewhere. `OMA`, `OMBIND` with `OMBVAR`, `OMV`, `OMI`, `OMF` (in decimal),
/// `OMSTR`, `OMS` and `OME` are read; `OMATTR` is read as the object it
/// attributes.
///
/// Reading is total: a part that cannot be read (an unknown element or
/// symbol, a malformed number, XML that is not well-formed) is an error in
/// the meaning, and the rest is still read.
///
/// ```
/// use uast_math::OpenMathReader;
///
/// let meaning = OpenMathReader::read(
///     "<OMOBJ><OMA><OMS cd=\"arith1\" name=\"plus\"/><OMV name=\"x\"/><OMI>1</OMI></OMA></OMOBJ>",
/// );
/// assert_eq!(meaning.to_string(), "plus(x, 1)");
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OpenMathReader;

impl OpenMathReader {
    /// The meaning of an OpenMath document, whose root is `OMOBJ` or one
    /// OpenMath element.
    pub fn read(source: &str) -> MathExpression {
        let document = match XmlParser::read(source) {
            Ok(document) => document,
            Err(error) => return MathExpression::error(format!("not well-formed XML: {error}")),
        };
        let root = document.root_element();
        if document.local_name(root) == Some("OMOBJ") {
            return match elements(&document, root).as_deref() {
                Ok([only]) => element(&document, *only, 0),
                Ok(_) => MathExpression::error("OMOBJ holds one object"),
                Err(error) => MathExpression::error(error.clone()),
            };
        }
        element(&document, root, 0)
    }
}

/// One OpenMath element's meaning.
fn element(document: &XmlDocument<'_>, id: NodeId, depth: usize) -> MathExpression {
    if depth > DEPTH_LIMIT {
        return MathExpression::error("elements nest too deeply");
    }
    let name = document.local_name(id).unwrap_or("");
    let attribute = |name: &str| document.attribute_value(id, name).unwrap_or_default();
    match name {
        "OMV" => MathExpression::variable(variable(&attribute("name"))),
        "OMS" => symbol(&attribute("cd"), &attribute("name")),
        "OMI" if !document.child_elements(id).is_empty() => {
            MathExpression::error("an OMI holds only a whole number")
        }
        "OMI" => {
            let text = document.text(id);
            match number(&text).filter(|value| value.is_integer()) {
                Some(value) => MathExpression::number(value),
                None => MathExpression::error(format!("{:?} is not a whole number", text.trim())),
            }
        }
        "OMF" => {
            let decimal = attribute("dec");
            match number(&decimal) {
                Some(value) => MathExpression::number(value),
                None => MathExpression::error("an OMF is read only from a plain decimal dec"),
            }
        }
        "OMSTR" => MathExpression::new(MathExpressionKind::Text(document.text(id)), None),
        "OMA" => match children(document, id) {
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
                None => MathExpression::error("OMA with nothing to apply"),
            },
            Err(error) => error,
        },
        "OMBIND" => bind(document, id, depth),
        "OME" => {
            let message = children(document, id)
                .ok()
                .and_then(|children| {
                    children
                        .into_iter()
                        .find(|&child| document.local_name(child) == Some("OMSTR"))
                })
                .map_or_else(|| "an error".to_string(), |text| document.text(text));
            MathExpression::error(message)
        }
        // The attributed object is the last child; its attributions are
        // annotations, not meaning.
        "OMATTR" if let Some(variable) = attributed_variable(document, id) => {
            MathExpression::variable(variable)
        }
        "OMATTR" => match children(document, id) {
            Ok(children) => match children.last() {
                Some(&last) => element(document, last, depth + 1),
                None => MathExpression::error("OMATTR with no object"),
            },
            Err(error) => error,
        },
        _ => MathExpression::error(format!("{name} is not an OpenMath object")),
    }
}

/// The child elements, or the error that text between them is.
fn children(document: &XmlDocument<'_>, id: NodeId) -> Result<Vec<NodeId>, MathExpression> {
    elements(document, id).map_err(MathExpression::error)
}

fn is_rational_symbol(document: &XmlDocument<'_>, id: NodeId) -> bool {
    document.local_name(id) == Some("OMS")
        && is_rational(
            &document.attribute_value(id, "cd").unwrap_or_default(),
            &document.attribute_value(id, "name").unwrap_or_default(),
        )
}

/// `OMBIND`: a binder symbol, an `OMBVAR` of `OMV`s, and the body.
fn bind(document: &XmlDocument<'_>, id: NodeId, depth: usize) -> MathExpression {
    let children = match children(document, id) {
        Ok(children) => children,
        Err(error) => return error,
    };
    let [binder, bvar, body] = children.as_slice() else {
        return MathExpression::error("OMBIND takes a binder, an OMBVAR and a body");
    };
    let binder = element(document, *binder, depth + 1);
    let MathExpressionKind::Symbol(binder) = binder.kind() else {
        return MathExpression::error("OMBIND's binder is not a symbol");
    };
    if document.local_name(*bvar) != Some("OMBVAR") {
        return MathExpression::error("OMBIND's variables are in an OMBVAR");
    }
    let mut variables = Vec::new();
    for variable_element in document.child_elements(*bvar) {
        let bound = match document.local_name(variable_element) {
            Some("OMV") => Some(variable(
                &document
                    .attribute_value(variable_element, "name")
                    .unwrap_or_default(),
            )),
            // An attributed variable: its style, if the attribution gives
            // one, or else the variable it attributes.
            Some("OMATTR") => attributed_variable(document, variable_element).or_else(|| {
                let inner = document.child_elements(variable_element);
                let last = *inner.last()?;
                (document.local_name(last) == Some("OMV"))
                    .then(|| variable(&document.attribute_value(last, "name").unwrap_or_default()))
            }),
            _ => None,
        };
        match bound {
            Some(bound) => variables.push(bound),
            None => return MathExpression::error("OMBVAR holds only OMV variables"),
        }
    }
    MathExpression::bind(*binder, variables, element(document, *body, depth + 1))
}

/// `OMATTR` attributing a style keyed by `uast1.mathvariant` to an `OMV`: a
/// variable whose style its name cannot carry, as the writer writes it.
fn attributed_variable(document: &XmlDocument<'_>, id: NodeId) -> Option<Variable> {
    let children = document.child_elements(id);
    let [pairs, omv] = children.as_slice() else {
        return None;
    };
    if document.local_name(*pairs) != Some("OMATP") || document.local_name(*omv) != Some("OMV") {
        return None;
    }
    let pairs = document.child_elements(*pairs);
    let name = document.attribute_value(*omv, "name").unwrap_or_default();
    pairs.chunks(2).find_map(|pair| {
        let [key, value] = pair else {
            return None;
        };
        let attribute = |name| document.attribute_value(*key, name).unwrap_or_default();
        (document.local_name(*key) == Some("OMS")
            && ContentDictionary::from_name(attribute("cd").trim())
                == Some(ContentDictionary::Uast1)
            && attribute("name").trim() == "mathvariant"
            && document.local_name(*value) == Some("OMSTR"))
        .then(|| annotated(&name, &document.text(*value)))
        .flatten()
    })
}
