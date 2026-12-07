use uast_core::AttributeValue;

/// The role a node of a shapefile's tree plays, written as its `role`
/// attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ShpRole {
    /// The root of a `.shp` file.
    Shapefile,
    /// The root of a `.shx` file.
    ShapefileIndex,
    /// The 100-byte header.
    Header,
    /// One entry of the index.
    Entry,
    /// The part start indices of a record.
    Parts,
    /// The part types of a multipatch.
    PartTypes,
    /// The points of a record.
    Points,
    /// The height range and values.
    Z,
    /// The measure range and values.
    M,
}

impl ShpRole {
    /// The text the `role` attribute carries.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Shapefile => "shapefile",
            Self::ShapefileIndex => "shapefile-index",
            Self::Header => "header",
            Self::Entry => "entry",
            Self::Parts => "parts",
            Self::PartTypes => "part_types",
            Self::Points => "points",
            Self::Z => "z",
            Self::M => "m",
        }
    }

    /// The `role` attribute.
    pub(crate) fn attribute(self) -> (String, AttributeValue) {
        (
            "role".to_string(),
            AttributeValue::Text(self.name().to_string()),
        )
    }
}
