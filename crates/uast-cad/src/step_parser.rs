//! Reads STEP files.

use crate::step_lexer::lex;
use crate::step_reader::StepReader;
use crate::{CadError, StepDocument};

/// Reads a STEP file (ISO 10303-21, editions 1 to 3, which IFC files also
/// are) into the cad dialect.
///
/// Every byte is in one token. Each instance is an `Instance` node holding
/// a `Record` for its entity, or one per part of a complex instance; nested
/// lists are `List` nodes and typed values `Typed` nodes. A reference token
/// `#12` carries the `instance` it names and a `target` that is that
/// instance's node; a reference to an instance the file does not declare is
/// a [`crate::CadIssue::DanglingReference`]. A string token whose escapes
/// decode to other text carries that text as its `value`.
pub struct StepParser;

impl StepParser {
    /// Reads a STEP file.
    pub fn parse(source: &[u8]) -> Result<StepDocument, CadError> {
        let lexemes = lex(source)?;
        StepReader::new(source, lexemes).read()
    }
}
