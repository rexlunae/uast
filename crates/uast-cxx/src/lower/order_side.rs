/// Which operand of an assignment is being lowered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrderSide {
    Left,
    Right,
}
