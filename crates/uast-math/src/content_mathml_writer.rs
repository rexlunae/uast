//! Writing a meaning as Strict Content MathML.

use std::fmt::Write;

use crate::xml_text::{escape, variable_name};
use crate::{MathExpression, MathExpressionKind};

/// Writes a meaning as Strict Content MathML (MathML 3, chapter 4): `apply`,
/// `bind` and `bvar`, `ci`, `cn`, `cs`, `cerror`, and every symbol as a
/// `csymbol` naming its content dictionary. A rational that is not a whole
/// number is `nums1.rational` applied to its numerator and denominator.
///
/// ```
/// use uast_math::{ContentMathmlWriter, Conventions, Interpretation, LatexReader};
///
/// let tree = LatexReader::parse("x^2").unwrap();
/// let meaning = Interpretation::of(&tree, &Conventions::default());
/// assert_eq!(
///     ContentMathmlWriter::write(meaning.expression()),
///     "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><apply>\
///      <csymbol cd=\"arith1\">power</csymbol><ci>x</ci><cn type=\"integer\">2</cn>\
///      </apply></math>"
/// );
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ContentMathmlWriter;

impl ContentMathmlWriter {
    /// The MathML namespace.
    pub const NAMESPACE: &'static str = "http://www.w3.org/1998/Math/MathML";

    /// A `math` element holding the meaning.
    pub fn write(expression: &MathExpression) -> String {
        let mut out = format!("<math xmlns=\"{}\">", Self::NAMESPACE);
        Self::element(expression, &mut out);
        out.push_str("</math>");
        out
    }

    /// The meaning as one Content MathML element, with no `math` around it.
    pub fn element(expression: &MathExpression, out: &mut String) {
        match expression.kind() {
            MathExpressionKind::Number(value) => {
                if value.is_integer() {
                    let _ = write!(out, "<cn type=\"integer\">{}</cn>", value.numerator());
                } else {
                    let _ = write!(
                        out,
                        "<apply><csymbol cd=\"nums1\">rational</csymbol>\
                         <cn type=\"integer\">{}</cn><cn type=\"integer\">{}</cn></apply>",
                        value.numerator(),
                        value.denominator()
                    );
                }
            }
            MathExpressionKind::Variable(variable) => {
                let _ = write!(out, "<ci>{}</ci>", escape(&variable_name(variable)));
            }
            MathExpressionKind::Symbol(symbol) => {
                let _ = write!(
                    out,
                    "<csymbol cd=\"{}\">{}</csymbol>",
                    symbol.dictionary(),
                    symbol.name()
                );
            }
            MathExpressionKind::Apply { head, arguments } => {
                out.push_str("<apply>");
                Self::element(head, out);
                for argument in arguments {
                    Self::element(argument, out);
                }
                out.push_str("</apply>");
            }
            MathExpressionKind::Bind {
                binder,
                variables,
                body,
            } => {
                let _ = write!(
                    out,
                    "<bind><csymbol cd=\"{}\">{}</csymbol>",
                    binder.dictionary(),
                    binder.name()
                );
                for variable in variables {
                    let _ = write!(
                        out,
                        "<bvar><ci>{}</ci></bvar>",
                        escape(&variable_name(variable))
                    );
                }
                Self::element(body, out);
                out.push_str("</bind>");
            }
            MathExpressionKind::Text(text) => {
                let _ = write!(out, "<cs>{}</cs>", escape(text));
            }
            MathExpressionKind::Error(reason) => {
                let _ = write!(
                    out,
                    "<cerror><csymbol cd=\"uast1\">unreadable</csymbol><cs>{}</cs></cerror>",
                    escape(reason)
                );
            }
        }
    }
}
