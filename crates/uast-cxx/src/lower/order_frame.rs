use super::OrderSide;

/// One assignment's operand lowering, whose cleanups are moved when a
/// built-in assignment sequences the right operand before the left.
#[derive(Debug, Clone)]
pub(crate) struct OrderFrame {
    /// Index in `temporaries` where the left operand's temporaries begin.
    pub(crate) barrier: usize,
    /// How many temporaries the left operand made.
    pub(crate) left_len: usize,
    /// Which operand is being lowered now.
    pub(crate) side: OrderSide,
    /// The first cleanup order made by this assignment's operands.
    pub(crate) start_order: usize,
    /// The first cleanup order made after the left operand, once read.
    pub(crate) left_end_order: usize,
}
