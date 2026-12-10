/// The kind of coordinate system a WKT 2 `CS` element names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WktCsKind {
    Cartesian,
    Ellipsoidal,
    Vertical,
    Spherical,
    /// Any other kind (`affine`, `ordinal`, `temporalCount`, ...), which the
    /// reader does not classify by.
    Other,
}

impl WktCsKind {
    /// The kind a `CS` element's first argument names, in any letter case.
    pub(crate) fn from_name(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "cartesian" => Self::Cartesian,
            "ellipsoidal" => Self::Ellipsoidal,
            "vertical" => Self::Vertical,
            "spherical" => Self::Spherical,
            _ => Self::Other,
        }
    }
}
