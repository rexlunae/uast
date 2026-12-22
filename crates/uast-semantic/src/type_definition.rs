use crate::{CallingConvention, CaptureKind, CellKind, Field, Hold, TypeId, ValueType, Variant};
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
    /// One value of `target` that lives outside the reference, reached
    /// through [`ValueType::Reference`]s as `hold` says: the intent of a
    /// pointer in C, C++, Pascal or Go that is used to read or write one
    /// value another variable holds, of a `ref`, `inout` or `var` parameter
    /// in C#, Swift, Pascal or Ada, and of a reference in C++ or Rust.
    /// [`Target`](crate::ExpressionKind::Target) reads the value and a
    /// [`Projection::Target`](crate::Projection::Target) step of a place
    /// writes it. When `nullable`, the reference may reach nothing: it is
    /// then equal to the [`Zero`](crate::ExpressionKind::Zero) of its type,
    /// and reading or writing through it stops the program.
    Access {
        target: ValueType,
        hold: Hold,
        nullable: bool,
    },
    /// Values of `element`, one after another: as many as the run has,
    /// which is a matter of the run and not of its type. No variable holds
    /// a run; it is the `target` of an [`Access`](Self::Access), and a
    /// reference to that access reaches all of it: the intent of a pointer
    /// in C, C++ or Pascal that is indexed or moved along an array, of a
    /// slice in Go, Rust or D, of a span in C++ or C#, and of an open array
    /// parameter in Pascal or Ada. A [`Projection::Index`](crate::Projection::Index)
    /// after [`Projection::Target`](crate::Projection::Target) reaches one
    /// element; an index the run has no element for stops the program. A
    /// [`Borrow`](crate::ExpressionKind::Borrow) of an array is a
    /// reference to the run of its elements, and one of a single value a
    /// reference to a run of one.
    ///
    /// A run that is `terminated` has a zero for its last element and for
    /// no other, so that it is known to end where its first zero is: the
    /// intent of a string in C that is read up to its end and of a
    /// `PChar` in Pascal. Its element is a fixed integer, and only a
    /// borrow that does not write reaches it.
    ///
    /// A terminated run of 8-bit elements that is `utf8` holds
    /// well-formed UTF-8 before its zero: text, as a string is in Rust,
    /// Go or Swift. Its elements are still the bytes of the encoding,
    /// the zero after them.
    Run {
        element: ValueType,
        #[serde(default)]
        terminated: bool,
        #[serde(default)]
        utf8: bool,
    },
    /// A set of methods a value may be called by whatever record it is
    /// of: the intent of an interface in Go, Java, C# or Kotlin, a
    /// protocol in Swift or Objective-C, a trait in Rust, and a C++ class
    /// of virtual functions. No variable holds an interface; it is the
    /// `target` of an [`Access`](Self::Access), and a reference to that
    /// access reaches one value of some record that implements the
    /// interface ([`Program::implementations`](crate::Program::implementations)).
    /// Which record is a matter of the reference and not of its type.
    /// Such a reference is made by a [`Borrow`](crate::ExpressionKind::Borrow)
    /// of a value of a record that implements the interface, or of the
    /// target of another reference to it. All that is done with it is to
    /// call the interface's methods, each by its
    /// [`function`](crate::InterfaceMethod::function), which runs the
    /// implementing function of the record the reference was borrowed
    /// from; to lend it on; and to compare it with the zero of its type
    /// when it may reach nothing.
    Interface {
        name: String,
        methods: Vec<crate::InterfaceMethod>,
        span: Span,
    },
    /// Algebraic sum type / tagged union (Rust/Swift `enum`, Kotlin `sealed class`,
    /// TypeScript discriminated union, C++ `std::variant`, OCaml/Haskell ADT).
    Enum {
        name: String,
        variants: Vec<Variant>,
        /// Optional explicit integer discriminant type (e.g. `Fixed { bits: 8, .. }`).
        #[serde(default)]
        discriminant: Option<ValueType>,
        span: Span,
    },
    /// Value-level optional (`Option<T>`, C++ `std::optional<T>`, Swift `T?`).
    Optional { value: ValueType },
    /// Statically typed fixed-arity heterogeneous product (`(T0, T1, ...)`).
    Tuple { elements: Vec<ValueType> },
    /// Statically typed associative map (`BTreeMap<K, V>` when `ordered`,
    /// `HashMap<K, V>` when unordered).
    Mapping {
        key: ValueType,
        value: ValueType,
        #[serde(default)]
        ordered: bool,
    },
    /// Statically typed set (`BTreeSet<T>` when `ordered`, `HashSet<T>` when unordered).
    Set {
        element: ValueType,
        #[serde(default)]
        ordered: bool,
    },
    /// Statically typed callable (function pointer or closure type).
    Function {
        parameters: Vec<ValueType>,
        return_type: ValueType,
        #[serde(default)]
        capture: CaptureKind,
        #[serde(default)]
        calling_convention: CallingConvention,
        #[serde(default)]
        variadic: bool,
    },
    /// Interior-mutability or synchronized wrapper around `inner`
    /// (`Cell<T>`, `RefCell<T>`, `Mutex<T>`, `RwLock<T>`, `Atomic*`).
    Cell {
        inner: ValueType,
        #[serde(default)]
        kind: CellKind,
    },
    /// Asynchronous computation resolving to `output` (`Future`, `Promise`, `Task`).
    Future { output: ValueType },
    /// Resumable generator/coroutine yielding `yielded` and returning `returned`.
    Generator {
        yielded: ValueType,
        returned: ValueType,
    },
    /// Typed concurrent message-passing channel (`capacity: None` = unbounded,
    /// `Some(0)` = synchronous/unbuffered, `Some(n)` = bounded).
    Channel {
        element: ValueType,
        #[serde(default)]
        capacity: Option<u64>,
    },
    /// Handle to a spawned concurrent task or thread returning `result`.
    ThreadHandle { result: ValueType },
    /// Instantiation of a generic [`TypeDefinition`] with concrete type arguments.
    GenericInstance {
        base: TypeId,
        arguments: Vec<ValueType>,
    },
}
