use super::scalar::Scalar;

/// What one piece of a block the machine lowering builds, resizes or repeats
/// holds: a scalar written from a value, or a run of bytes copied from an
/// address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Piece {
    /// A scalar, written from a value.
    Scalar(Scalar),
    /// This many bytes, copied from an address.
    Bytes(u64),
}

impl Piece {
    /// Its name in a call the machine lowering writes: the scalar's, or `c`
    /// and the count of bytes.
    pub(crate) fn name(self) -> String {
        match self {
            Self::Scalar(scalar) => scalar.name(),
            Self::Bytes(size) => format!("c{size}"),
        }
    }

    /// The piece a call names.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name.strip_prefix('c') {
            Some(size) => size.parse().ok().map(Self::Bytes),
            None => Scalar::from_name(name).map(Self::Scalar),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for p in [
            Piece::Scalar(Scalar::Pointer),
            Piece::Scalar(Scalar::Integer {
                bits: 8,
                signed: false,
            }),
            Piece::Bytes(24),
            Piece::Bytes(0),
        ] {
            assert_eq!(Piece::from_name(&p.name()), Some(p));
        }
        assert_eq!(Piece::from_name("c"), None);
        assert_eq!(Piece::from_name("cx"), None);
        assert_eq!(Piece::from_name("i12"), None);
    }
}
