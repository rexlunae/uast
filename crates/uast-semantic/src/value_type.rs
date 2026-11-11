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
/// [`Program::types`](crate::Program::types), copied whole as a value;
/// `Reference` reaches a shared object or list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ValueType {
    Integer,
    Float,
    Boolean,
    String,
    /// A string of bytes, not of text.
    Bytes,
    Unit,
    Fixed {
        bits: u16,
        signedness: Signedness,
    },
    Pointer,
    Aggregate(TypeId),
    /// A reference to a shared object or list the program defines in
    /// [`Program::types`](crate::Program::types). Copying one copies the
    /// reference: every copy reaches the same object, and a change made
    /// through one is seen through all.
    Reference(TypeId),
    /// A value whose kind is known only when the program runs, as in
    /// dynamically typed languages: any of the values the dynamic
    /// expressions make (maps, tuples, functions, classes and their
    /// objects, modules) or of the scalars and lists above.
    Dynamic,
}
