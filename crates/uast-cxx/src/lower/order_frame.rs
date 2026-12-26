use super::OrderSide;

/// One assignment's operand lowering, whose temporaries are moved when a
/// built-in assignment sequences the right operand before the left.
#[derive(Debug, Clone)]
pub(crate) struct OrderFrame {
    /// Index in `temporaries` where the left operand's temporaries begin.
    pub(crate) barrier: usize,
    /// How many temporaries the left operand made.
    pub(crate) left_len: usize,
    /// Which operand is being lowered now.
    pub(crate) side: OrderSide,
}
