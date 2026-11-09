use crate::tiff_reader::Reader;
use crate::{Tiff, TiffError};
use serde::{Deserialize, Serialize};

/// A reader for a TIFF or BigTIFF file's structure: its header and the chain of
/// image file directories, with every entry's values. The pixels stay bytes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TiffParser;

impl TiffParser {
    /// Reads the header and every directory.
    pub fn parse(bytes: &[u8]) -> Result<Tiff, TiffError> {
        Reader::read(bytes, "tiff")
    }
}
