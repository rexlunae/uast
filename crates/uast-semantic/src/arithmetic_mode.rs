use serde::{Deserialize, Serialize};

/// Overflow and failure semantics for fixed-width integer arithmetic
/// ([`ExpressionKind::CheckedBinary`](crate::ExpressionKind::CheckedBinary),
/// [`ExpressionKind::CheckedUnary`](crate::ExpressionKind::CheckedUnary)).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArithmeticMode {
    /// Modular arithmetic modulo 2^bits (C unsigned, Go/Java integers, Rust `wrapping_*`).
    #[default]
    Wrapping,
    /// Yields an [`Optional`](crate::TypeDefinition::Optional) of the operand type:
    /// `Some(result)` when in range, `None` on overflow or division by zero.
    Checked,
    /// Clamps at the type's minimum or maximum on overflow (Rust `saturating_*`, DSP/SIMD).
    Saturating,
    /// Traps (stops the program / panics) on overflow (Swift, C# `checked`, Rust debug, Ada).
    Trapping,
    /// Source language declares signed overflow undefined (C/C++ signed arithmetic).
    UndefinedOnOverflow,
}
