//! An index list of an X3D face or line set beside its coordinate indices.

/// An index list to check against the node it indexes.
pub(crate) struct X3dIndexField {
    pub(crate) field: &'static str,
    /// The nodes it may index, with the values one of each holds.
    pub(crate) nodes: &'static [(&'static str, usize)],
    /// The field saying whether it gives values per vertex or per face.
    pub(crate) per_vertex: Option<&'static str>,
}

/// The index lists an `IndexedFaceSet` or `IndexedLineSet` has beside
/// `coordIndex`.
pub(crate) const INDEX_FIELDS: [X3dIndexField; 3] = [
    X3dIndexField {
        field: "colorIndex",
        nodes: &[("Color", 3), ("ColorRGBA", 4)],
        per_vertex: Some("colorPerVertex"),
    },
    X3dIndexField {
        field: "normalIndex",
        nodes: &[("Normal", 3)],
        per_vertex: Some("normalPerVertex"),
    },
    X3dIndexField {
        field: "texCoordIndex",
        nodes: &[("TextureCoordinate", 2)],
        per_vertex: None,
    },
];
