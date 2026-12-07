//! Writing a meaning as OpenMath XML.

use std::fmt::Write;

use crate::xml_text::{escape, variable_name};
use crate::{MathExpression, MathExpressionKind, Variable};

/// Writes a meaning as an OpenMath 2 object in the XML encoding: `OMA`,
/// `OMBIND` and `OMBVAR`, `OMV`, `OMI`, `OMSTR`, `OME`, and every symbol as an
/// `OMS` naming its content dictionary. A rational that is not a whole number
/// is `nums1.rational` applied to its numerator and denominator.
///
/// ```
/// use uast_math::{Conventions, Interpretation, LatexReader, OpenMathWriter};
///
/// let tree = LatexReader::parse(r"\frac{1}{2}").unwrap();
/// let meaning = Interpretation::of(&tree, &Conventions::default());
/// assert_eq!(
///     OpenMathWriter::write(meaning.expression()),
///     "<OMOBJ xmlns=\"http://www.openmath.org/OpenMath\" version=\"2.0\">\
///      <OMA><OMS cd=\"arith1\" name=\"divide\"/><OMI>1</OMI><OMI>2</OMI></OMA></OMOBJ>"
/// );
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OpenMathWriter;

impl OpenMathWriter {
    /// The OpenMath namespace.
    pub const NAMESPACE: &'static str = "http://www.openmath.org/OpenMath";

    /// An `OMOBJ` holding the meaning.
    pub fn write(expression: &MathExpression) -> String {
        let mut out = format!("<OMOBJ xmlns=\"{}\" version=\"2.0\">", Self::NAMESPACE);
        Self::element(expression, &mut out);
        out.push_str("</OMOBJ>");
        out
    }

    /// A variable as `OMV`. A style its name cannot carry is an attribution
    /// in `OMATTR`, keyed by `uast1.mathvariant`.
    fn omv(variable: &Variable, out: &mut String) {
        let (name, variant) = variable_name(variable);
        match variant {
            None => {
                let _ = write!(out, "<OMV name=\"{}\"/>", escape(&name));
            }
            Some(variant) => {
                let _ = write!(
                    out,
                    "<OMATTR><OMATP><OMS cd=\"uast1\" name=\"mathvariant\"/><OMSTR>{}</OMSTR></OMATP><OMV name=\"{}\"/></OMATTR>",
                    variant.label(),
                    escape(&name)
                );
            }
        }
    }

    /// The meaning as one OpenMath element, with no `OMOBJ` around it.
    pub fn element(expression: &MathExpression, out: &mut String) {
        match expression.kind() {
            MathExpressionKind::Number(value) => {
                if value.is_integer() {
                    let _ = write!(out, "<OMI>{}</OMI>", value.numerator());
                } else {
                    let _ = write!(
                        out,
                        "<OMA><OMS cd=\"nums1\" name=\"rational\"/><OMI>{}</OMI><OMI>{}</OMI></OMA>",
                        value.numerator(),
                        value.denominator()
                    );
                }
            }
            MathExpressionKind::Variable(variable) => {
                Self::omv(variable, out);
            }
            MathExpressionKind::Symbol(symbol) => {
                let _ = write!(
                    out,
                    "<OMS cd=\"{}\" name=\"{}\"/>",
                    symbol.dictionary().name(),
                    symbol.name()
                );
            }
            MathExpressionKind::Apply { head, arguments } => {
                out.push_str("<OMA>");
                Self::element(head, out);
                for argument in arguments {
                    Self::element(argument, out);
                }
                out.push_str("</OMA>");
            }
            MathExpressionKind::Bind {
                binder,
                variables,
                body,
            } => {
                let _ = write!(
                    out,
                    "<OMBIND><OMS cd=\"{}\" name=\"{}\"/><OMBVAR>",
                    binder.dictionary().name(),
                    binder.name()
                );
                for variable in variables {
                    Self::omv(variable, out);
                }
                out.push_str("</OMBVAR>");
                Self::element(body, out);
                out.push_str("</OMBIND>");
            }
            MathExpressionKind::Text(text) => {
                let _ = write!(out, "<OMSTR>{}</OMSTR>", escape(text));
            }
            MathExpressionKind::Error(reason) => {
                let _ = write!(
                    out,
                    "<OME><OMS cd=\"uast1\" name=\"unreadable\"/><OMSTR>{}</OMSTR></OME>",
                    escape(reason)
                );
            }
        }
    }
}
