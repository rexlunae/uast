//! The value of a GeoTIFF key.

use serde::{Deserialize, Serialize};
use uast_core::Ordinate;

/// Where a key's value was found, as its location says.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeoKeyValue {
    /// Location 0: the value is the entry's own short.
    Short(u16),
    /// Location 34735: shorts from the key directory itself.
    Shorts(Vec<u16>),
    /// Location 34736: doubles from `GeoDoubleParamsTag`.
    Doubles(Vec<Ordinate>),
    /// Location 34737: text from `GeoAsciiParamsTag`, without its `|` terminator.
    Text(String),
    /// A location or a range the file does not have.
    Missing,
}
