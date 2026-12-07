/// The direction an `AXIS` element names, as far as the axis order needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WktAxisDirection {
    North,
    South,
    East,
    West,
    Up,
    Down,
    /// `geocentricX`, `geocentricY` or `geocentricZ`.
    Geocentric,
    /// The direction `other`.
    Other,
    /// Any direction the axis order does not use (`displayRight`, `future`).
    Unlisted,
}

impl WktAxisDirection {
    /// The direction a WKT axis direction names, in any letter case.
    pub(crate) fn from_name(name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "north" => Self::North,
            "south" => Self::South,
            "east" => Self::East,
            "west" => Self::West,
            "up" => Self::Up,
            "down" => Self::Down,
            "other" => Self::Other,
            _ if name.starts_with("geocentric") => Self::Geocentric,
            _ => Self::Unlisted,
        }
    }

    /// Whether the direction runs along the east-west axis.
    pub(crate) const fn is_east_west(self) -> bool {
        matches!(self, Self::East | Self::West)
    }

    /// Whether the direction runs along the north-south axis.
    pub(crate) const fn is_north_south(self) -> bool {
        matches!(self, Self::North | Self::South)
    }

    /// Whether the direction is vertical.
    pub(crate) const fn is_vertical(self) -> bool {
        matches!(self, Self::Up | Self::Down)
    }

    /// Whether the direction starts a geocentric order.
    pub(crate) const fn is_geocentric(self) -> bool {
        matches!(self, Self::Geocentric | Self::Other)
    }
}
