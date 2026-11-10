use crate::{Field, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// A compound type, which [`ValueType::Aggregate`] names by its index in
/// [`Program::types`](crate::Program::types). Values of these types are copied
/// whole, as scalars are: assigning or passing one copies every field or element.
///
/// In memory a type is laid out by [`Program::layout`](crate::Program::layout):
/// a record's fields in order, each at the next multiple of its alignment (or all
/// at offset 0 when the record is `overlapping`, a union), and an array's
/// elements one after another. Any language whose records and arrays copy as
/// values (C, C++, Rust, Go, Swift structs, Fortran derived types, Pascal
/// records) lowers to these directly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeDefinition {
    /// Named fields. When `overlapping`, the fields share their storage (a
    /// union): writing one changes what the others read.
    Record {
        name: String,
        fields: Vec<Field>,
        #[serde(default)]
        overlapping: bool,
        span: Span,
    },
    /// `length` elements of one type.
    Array { element: ValueType, length: u64 },
    /// A shared, mutable object with named fields, reached through
    /// [`ValueType::Reference`]s: the intent of a class instance in Python,
    /// Java, C#, JavaScript or Ruby. It lives as long as a reference to it does.
    Object {
        name: String,
        fields: Vec<Field>,
        span: Span,
    },
    /// A shared list of `element`s that grows at its end, reached through
    /// [`ValueType::Reference`]s: Python's `list`, Java's `ArrayList`,
    /// JavaScript's arrays.
    List { element: ValueType },
}
