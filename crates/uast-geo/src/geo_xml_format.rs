//! The XML encodings of geometry this crate reads.

use serde::{Deserialize, Serialize};

/// KML, GPX or GML: the three XML vocabularies for geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeoXmlFormat {
    /// Keyhole Markup Language, OGC 07-147r2 (2.2).
    Kml,
    /// GPS Exchange Format, 1.0 or 1.1.
    Gpx,
    /// Geography Markup Language, 2, 3.1 or 3.2, in its simple-features profile.
    Gml,
}

impl GeoXmlFormat {
    /// The language a tree of this format is labelled with.
    pub const fn language(self) -> &'static str {
        match self {
            Self::Kml => "code:kml",
            Self::Gpx => "code:gpx",
            Self::Gml => "code:gml",
        }
    }
}
