//! Reads Modelica source.

use crate::modelica_reader::ModelicaReader;
use crate::{ModelicaDocument, ModelicaError};

/// Reads Modelica 3.x source files to their class structure.
pub struct ModelicaParser;

impl ModelicaParser {
    /// Reads one `.mo` file.
    pub fn parse(source: &str) -> Result<ModelicaDocument, ModelicaError> {
        ModelicaReader::new(source)?.read()
    }
}
