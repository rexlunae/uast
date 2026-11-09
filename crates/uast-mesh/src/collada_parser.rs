//! Reads COLLADA documents.

use crate::collada_reader::ColladaReader;
use crate::{ColladaDocument, ColladaError};

/// Reads COLLADA 1.4 and 1.5 (`.dae`) documents to the structure of their
/// geometry and visual scenes.
pub struct ColladaParser;

impl ColladaParser {
    pub fn parse(source: &str) -> Result<ColladaDocument, ColladaError> {
        ColladaReader::new(uast_xml::XmlParser::read(source)?)?.read()
    }
}
