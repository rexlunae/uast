use crate::{Signedness, TypeId};
use serde::{Deserialize, Serialize};

/// Scalar semantics, independent of source spellings and target representation.
/// Integer is mathematical (unbounded); Float is IEEE-754 binary64, and
/// Float32 IEEE-754 binary32, each of its results rounded to binary32.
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
    /// An IEEE-754 binary32 float (C's `float`): four bytes in memory, and
    /// arithmetic on it rounds each result to binary32. A
    /// [`Convert`](crate::ExpressionKind::Convert) to it rounds to the
    /// nearest binary32; one from it to `Float` is exact.
    Float32,
    Boolean,
    String,
    /// A string of bytes, not of text.
    Bytes,
    Unit,
    Fixed {
        bits: u16,
        signedness: Signedness,
    },
    /// `lanes` `Fixed` integers of `bits` and `signedness` side by side, as SIMD
    /// registers and vector extensions hold them. Lane 0 holds the lowest bits: lane
    /// `i` is bits `i * bits` up to `(i + 1) * bits` of the whole.
    ///
    /// Arithmetic, bitwise and shift operators act on each lane as on a `Fixed`
    /// integer, and a comparison sets a lane to all ones where it holds and to zero
    /// where it does not. An [`Index`](crate::ExpressionKind::Index) reads one lane,
    /// an [`Array`](crate::ExpressionKind::Array) builds a vector from its lanes, and
    /// a [`Convert`](crate::ExpressionKind::Convert) to a vector or `Fixed` integer
    /// of the same total width keeps every bit where it is.
    Vector {
        lanes: u16,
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
