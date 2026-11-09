//! Reads IGES files.

use crate::iges_reader::IgesReader;
use crate::{CadError, IgesDocument};

/// Reads a fixed-format IGES file into the cad dialect, at the depth of its
/// sections.
///
/// Each 80-column line is a `Line` node whose data columns, section letter,
/// sequence number and line end are tokens; two directory lines are an
/// `Entry` carrying `entity_type`, `form` and `pointer_ok`. The start text,
/// the global parameters (delimiters, names, unit, version) and the
/// directory are read into the document. The rules checked are the order
/// of sections, the numbering of lines, the terminate line's counts, and
/// that each entry's parameter lines are where it says and point back at
/// it. Entities' parameters are kept as text, not read.
pub struct IgesParser;

impl IgesParser {
    /// Reads an IGES file.
    pub fn parse(source: &[u8]) -> Result<IgesDocument, CadError> {
        IgesReader::new(source).read()
    }
}
