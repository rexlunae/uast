//! Reading Presentation MathML into the math dialect.

mod converter;
mod item;

use serde::{Deserialize, Serialize};
use uast_core::{MathDisplay, MathNode, Tree, TreeError};
use uast_xml::XmlParser;

use crate::layout_builder::{LayoutBuilder, text};
use converter::Converter;

/// Reads a formula written in Presentation MathML into a `math` layout tree:
/// `Root { language: code:mathml } › Formula { display } › …`.
///
/// MathML's elements are the dialect's kinds, so the tree is the document's own
/// shape: `<mfrac>` is a `Fraction`, `<msubsup>` a `Script`, `<mtable>` a
/// `Table`, and the elements that take an inferred row (`<msqrt>`, `<mstyle>`,
/// `<mtd>`, …) hold one. Token elements are leaves over the whole element, with
/// the character they mean as `value`: entity and character references are
/// resolved, MathML's named entities (`&alpha;`, `&InvisibleTimes;`) included,
/// and a styled letter folds to its base and `variant`.
///
/// The tree is lossless: tags, comments, the prolog and white space between
/// elements are `Token` children of the node they sit in. Reading is total: a
/// document that is not well-formed XML, an element MathML does not define, the
/// wrong number of arguments or an unknown entity becomes an `Error` node over
/// its span, and the rest of the formula is still read.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MathmlReader;

impl MathmlReader {
    /// The wire form of the language a MathML formula's root names.
    pub const LANGUAGE: &'static str = "code:mathml";

    /// The MathML namespace. Elements in it, or in no namespace, are read.
    pub const NAMESPACE: &'static str = "http://www.w3.org/1998/Math/MathML";

    /// Reads `source` into a layout tree.
    pub fn parse(source: &str) -> Result<Tree, TreeError> {
        match XmlParser::read(source) {
            Ok(document) => Converter::new(&document).formula(),
            Err(error) => {
                let mut out = LayoutBuilder::new();
                let message = format!("not well-formed XML: {error}");
                let error = out.error(0, source.len(), &message, &[])?;
                let formula = out.node(
                    MathNode::Formula,
                    0,
                    source.len(),
                    vec![("display".into(), text(MathDisplay::Inline.name()))],
                    &[error],
                )?;
                out.finish(formula, source.len(), Self::LANGUAGE)
            }
        }
    }
}
