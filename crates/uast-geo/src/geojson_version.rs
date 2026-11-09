//! Which GeoJSON a document is.

use serde::{Deserialize, Serialize};
use uast_core::SourceLanguage;

/// The two GeoJSONs.
///
/// The 2008 specification let a document name its coordinate reference system
/// in a `crs` member. RFC 7946 (2016) removed the member and fixed WGS 84
/// longitude–latitude for every document. A document with a `crs` member is
/// therefore read as the 2008 format, and one without as the RFC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeoJsonVersion {
    /// RFC 7946, written `code:geojson`.
    Rfc7946,
    /// The 2008 specification, written `code:geojson@2008`.
    Draft2008,
}

impl GeoJsonVersion {
    /// The language a tree of this version declares at its root.
    pub fn language(self) -> SourceLanguage {
        let written = match self {
            Self::Rfc7946 => "code:geojson",
            Self::Draft2008 => "code:geojson@2008",
        };
        written.parse().expect("geojson is a listed grammar")
    }
}

#[cfg(test)]
mod tests {
    use super::GeoJsonVersion;

    #[test]
    fn each_version_names_its_language() {
        assert_eq!(
            GeoJsonVersion::Rfc7946.language().to_string(),
            "code:geojson"
        );
        assert_eq!(
            GeoJsonVersion::Draft2008.language().to_string(),
            "code:geojson@2008"
        );
    }
}
