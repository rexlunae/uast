use crate::{Signedness, TypeId};
use serde::{Deserialize, Serialize};

/// Scalar semantics, independent of source spellings and target representation.
/// Integer is mathematical (unbounded); Float is IEEE-754 binary64.
///
/// `Fixed` and `Pointer` hold what machine code computes: a `Fixed` integer is `bits`
/// wide and its arithmetic wraps modulo 2^bits; a `Pointer` is the address of a byte,
/// which [`Load`](crate::ExpressionKind::Load) and
/// [`Store`](crate::Statement::Store) read and write through.
///
/// `Aggregate` is a record or array the program defines in
/// [`Program::types`](crate::Program::types).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ValueType {
    Integer,
    Float,
    Boolean,
    String,
    Unit,
    Fixed { bits: u16, signedness: Signedness },
    Pointer,
    Aggregate(TypeId),
}
