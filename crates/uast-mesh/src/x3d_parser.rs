//! Reads X3D documents.

use crate::x3d_reader::X3dReader;
use crate::{X3dDocument, X3dError};

/// Reads X3D scenes in their XML encoding (`.x3d`) to the structure of
/// their scene graph and geometry.
pub struct X3dParser;

impl X3dParser {
    pub fn parse(source: &str) -> Result<X3dDocument, X3dError> {
        X3dReader::new(uast_xml::XmlParser::read(source)?)?.read()
    }
}
