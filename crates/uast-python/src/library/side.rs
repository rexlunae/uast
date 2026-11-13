/// The side of its width a formatted value goes to when its format
/// specifier does not say: a number to the right, anything else to the
/// left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}
