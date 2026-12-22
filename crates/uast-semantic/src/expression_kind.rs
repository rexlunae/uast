use crate::{
    Argument, ArithmeticMode, AtomicOp, BinaryOp, Capture, Expression, Literal, MemoryOrdering,
    Place, Statement, UnaryOp, ValueType,
};
use serde::{Deserialize, Serialize};
use uast_core::ByteOrder;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpressionKind {
    Literal(Literal),
    /// A local binding or parameter, or else a [`Global`](crate::Global).
    Name(String),
    Binary {
        op: BinaryOp,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expression>,
    },
    Call {
        function: String,
        arguments: Vec<Expression>,
    },
    /// `value` as type `to`. Between `Fixed` integers it keeps the low bits when
    /// narrowing and extends by the source's signedness when widening; a Boolean
    /// becomes 0 or 1 and a `Fixed` or `Integer` becomes a Boolean by being nonzero;
    /// an `Integer` must fit the `Fixed` it becomes; a `Pointer` and a `Fixed` trade
    /// bits. A reference to an access that is never null becomes the one of the
    /// same target and hold that may be null, still reaching its value.
    Convert {
        to: ValueType,
        value: Box<Expression>,
    },
    /// The `value_type` stored at `address`, a `Pointer`, its bytes in `order`. The
    /// order is stated exactly when the value is wider than one byte (spec 0001 §4.4).
    Load {
        value_type: ValueType,
        address: Box<Expression>,
        order: Option<ByteOrder>,
    },
    /// The `field` of a record value, or of the object a reference reaches.
    Field {
        value: Box<Expression>,
        field: String,
    },
    /// The element at `index` of an array value (a `Fixed` index) or of the
    /// list a reference reaches (an `Integer` or `Fixed` index). An index
    /// outside the array or list stops the program.
    Index {
        value: Box<Expression>,
        index: Box<Expression>,
    },
    /// A record of `value_type` holding these fields, each named at most once
    /// and in the record's order; the fields not named are zero. A union
    /// (an overlapping record) names at most one.
    Record {
        value_type: ValueType,
        fields: Vec<(String, Expression)>,
    },
    /// An array of `value_type` holding these elements at these indices, in
    /// increasing order; the elements not given are zero.
    Array {
        value_type: ValueType,
        elements: Vec<(u64, Expression)>,
    },
    /// The value of `value_type` whose bytes are all zero: `0`, `false`, the
    /// null pointer, or a record or array of those.
    Zero(ValueType),
    /// The `Pointer` to a place. The place stays where it is for as long as
    /// its variable is in scope (for a global, always), and reading or writing
    /// it through the pointer is reading or writing the variable.
    Address(Place),
    /// A new object of the [`Object`](crate::TypeDefinition::Object) type
    /// `value_type` (a `Reference`) with every field given, in order.
    New {
        value_type: ValueType,
        fields: Vec<(String, Expression)>,
    },
    /// A new [`List`](crate::TypeDefinition::List) of `value_type` (a
    /// `Reference`) holding these elements.
    Sequence {
        value_type: ValueType,
        elements: Vec<Expression>,
    },
    /// How many elements a list holds now, as a `value_type` (`Integer` or
    /// `Fixed`).
    Length {
        value: Box<Expression>,
        value_type: ValueType,
    },
    /// A new shared map from keys to values, holding these entries in this
    /// order. A key given twice keeps its first place and its last value.
    Map {
        entries: Vec<(Expression, Expression)>,
    },
    /// A fixed sequence of values, compared and hashed by its elements.
    Tuple {
        elements: Vec<Expression>,
    },
    /// The function named `name` (one of [`Program::functions`](crate::Program::functions))
    /// as a value: a closure over the variables in scope where this is
    /// evaluated, which it reads and assigns as they are when it runs.
    Function {
        name: String,
    },
    /// Calls the value `callee` (a function, a class, a bound method or a
    /// function the host supplies) with `arguments`.
    Invoke {
        callee: Box<Expression>,
        arguments: Vec<Argument>,
    },
    /// `then_value` when `condition` holds, else `else_value`; only the one
    /// chosen is evaluated.
    Conditional {
        condition: Box<Expression>,
        then_value: Box<Expression>,
        else_value: Box<Expression>,
    },
    /// The part of a list, tuple or string from `start` up to `stop` by
    /// `step`; a missing bound is the whole extent, and a negative one counts
    /// from the end.
    Slice {
        value: Box<Expression>,
        start: Option<Box<Expression>>,
        stop: Option<Box<Expression>>,
        step: Option<Box<Expression>>,
    },
    /// The module named `module`, which the host finds (a library it
    /// supplies, or a file it reads and runs), run once however often it is
    /// imported.
    Import {
        module: String,
    },
    /// Runs `body` in a new scope nested in this one and gives the variables
    /// it bound there, as a map from their names to their values.
    Namespace {
        body: Vec<Statement>,
    },
    /// A new class named `name` with `bases` (classes, searched in order
    /// after it; a base that is a tuple stands for the classes in it, in
    /// order, and for none when it is empty) and the members `members` gives (a map from names to
    /// values). Calling a class makes an object of it, running its
    /// `constructor` member when it has one with the object and the call's
    /// arguments. Reading a member function through an object gives it bound
    /// to that object, which it receives as its first argument.
    Class {
        name: String,
        bases: Vec<Expression>,
        members: Box<Expression>,
        constructor: String,
    },
    /// Whether `name` is bound in scope, or by the host.
    Bound {
        name: String,
    },
    /// Sets the variable `name` to `value` as an assignment statement would
    /// (where it is bound, or here), and is that value: an assignment used
    /// as an expression (C's `a = b`, Python's `a := b`).
    Assign {
        name: String,
        value: Box<Expression>,
    },
    /// The address of the function `name` (one of
    /// [`Program::functions`](crate::Program::functions) or
    /// [`Program::declarations`](crate::Program::declarations)): a
    /// [`Pointer`](ValueType::Pointer) that [`CallAddress`](Self::CallAddress)
    /// calls. Two are equal when they are of the same function.
    FunctionAddress {
        name: String,
    },
    /// Calls the function whose [`FunctionAddress`](Self::FunctionAddress)
    /// `address` is with `arguments`, which it takes as its parameters'
    /// value types; it gives a `return_type`. A function of other
    /// parameters or result is not called so.
    CallAddress {
        address: Box<Expression>,
        arguments: Vec<Expression>,
        return_type: ValueType,
    },
    /// The value `reference`, a reference to an
    /// [`Access`](crate::TypeDefinition::Access), reaches. A reference that
    /// reaches nothing stops the program.
    Target {
        reference: Box<Expression>,
    },
    /// A reference of `value_type` (a `Reference` to an owned
    /// [`Access`](crate::TypeDefinition::Access)) that reaches a new value,
    /// `value`, of the access's target, which nothing else reaches: what
    /// an allocation that is then filled in is in C, `new T(...)` held by
    /// a `unique_ptr` in C++, `Box::new` in Rust.
    Own {
        value: Box<Expression>,
        value_type: ValueType,
    },
    /// A new [`Run`](crate::TypeDefinition::Run) of type `value_type`
    /// that has `count` elements (a fixed integer, taken as unsigned),
    /// each the `value`: what an [`Own`](Self::Own) of a run is made
    /// with, and found nowhere else. `value` is evaluated once, then
    /// `count`, and the one value is copied to each element; where an
    /// element holds an owner, which is not copied, `value` is the
    /// element's [`Zero`](Self::Zero). It is what an allocation of a count
    /// of elements is in C or Pascal, `new T[n]` in C++, `make([]T, n)`
    /// in Go and `vec![v; n]` in Rust.
    Repeat {
        value: Box<Expression>,
        count: Box<Expression>,
        value_type: ValueType,
    },
    /// Gives the run the owner in the variable `place` holds `count`
    /// elements (a fixed integer, taken as unsigned): the first are those
    /// it had, as many as both counts allow, and each new one is `value`.
    /// `count` is evaluated once, then `value`, which is copied to each
    /// new element; where an element holds an owner, `value` is the
    /// element's [`Zero`](Self::Zero). It gives no value, and is found
    /// only as what a statement evaluates. It is what growing or shrinking an allocation
    /// in place is in C, `SetLength` in Pascal, `resize` on a C++ vector
    /// and on a Rust `Vec`.
    Resize {
        place: Place,
        count: Box<Expression>,
        value: Box<Expression>,
    },
    /// A reference, good for as long as the program runs, to a run that
    /// is never written and holds `bytes` as elements of 8 bits and then
    /// a zero: `value_type` is a borrow that does not write of such a
    /// [`Run`](crate::TypeDefinition::Run), one that is terminated only
    /// when no byte of `bytes` is zero. It is what a string literal is in
    /// C, and a string constant in Pascal or Go passed where its bytes
    /// are read.
    Text {
        bytes: Vec<u8>,
        value_type: ValueType,
    },
    /// How many elements of the run or array `place`, of fixed integers,
    /// come before its first zero, as a `value_type` (a fixed integer).
    /// With no zero among them the program stops. It is what `strlen` is
    /// in C and `StrLen` in Pascal.
    Measure {
        place: Place,
        value_type: ValueType,
    },
    /// How many elements the run has that the owner or borrow in `place`
    /// reaches, as a `value_type` (a fixed integer). It is what `size()`
    /// is on a C++ vector or string and `len()` on a Rust `Vec` or slice.
    Count {
        place: Place,
        value_type: ValueType,
    },
    /// A new owner, of `value_type` (the type of the owner in `place`), of
    /// a run that holds a copy of each element of the run the owner in
    /// `place` reaches, in order; `place` keeps its own. Its elements hold
    /// no owners. It is what copying a C++ vector or string is, and
    /// `clone` on a Rust `Vec`.
    Duplicate {
        place: Place,
        value_type: ValueType,
    },
    /// The owner the variable `place` holds, taken out of it: the variable
    /// holds nothing after, and is not used again. Evaluated for nothing
    /// else, it ends the life of the value there: what a release is in C
    /// or Pascal, `delete` in C++, `drop` in Rust.
    Move {
        place: Place,
    },
    /// A reference of `value_type` (a `Reference` to a borrowed
    /// [`Access`](crate::TypeDefinition::Access)) that reaches `place`, for
    /// as long as the reference is used. The place's type is the access's
    /// target. A reference that may be null, borrowed from the target of
    /// a reference that may be null, is null where that one is.
    Borrow {
        place: Place,
        value_type: ValueType,
    },
    /// Fixed-width binary operation with explicit overflow/failure semantics.
    CheckedBinary {
        op: BinaryOp,
        left: Box<Expression>,
        right: Box<Expression>,
        mode: ArithmeticMode,
        /// Optional result type (required when `mode == ArithmeticMode::Checked`,
        /// where the result is `Aggregate(Optional)` of the operand type).
        #[serde(default)]
        result_type: Option<ValueType>,
    },
    /// Fixed-width unary operation with explicit overflow/failure semantics.
    CheckedUnary {
        op: UnaryOp,
        operand: Box<Expression>,
        mode: ArithmeticMode,
        #[serde(default)]
        result_type: Option<ValueType>,
    },
    /// Constructs a variant of a [`TypeDefinition::Enum`](crate::TypeDefinition::Enum).
    Variant {
        value_type: ValueType,
        variant: String,
        #[serde(default)]
        fields: Vec<(String, Expression)>,
    },
    /// Constructs `Some(value)` of a [`TypeDefinition::Optional`](crate::TypeDefinition::Optional).
    Some {
        value_type: ValueType,
        value: Box<Expression>,
    },
    /// Constructs `None` of a [`TypeDefinition::Optional`](crate::TypeDefinition::Optional).
    None {
        value_type: ValueType,
    },
    /// Statically typed closure value referencing `function` with explicit `captures`.
    Closure {
        function: String,
        value_type: ValueType,
        #[serde(default)]
        captures: Vec<Capture>,
    },
    /// Statically typed call through a value of [`TypeDefinition::Function`](crate::TypeDefinition::Function).
    CallValue {
        callee: Box<Expression>,
        arguments: Vec<Expression>,
    },
    /// Allocates a [`Hold::Shared`](crate::Hold::Shared) or [`Hold::Managed`](crate::Hold::Managed)
    /// reference reaching `value`.
    Share {
        value: Box<Expression>,
        value_type: ValueType,
    },
    /// Clones a [`Hold::Shared`](crate::Hold::Shared), [`Hold::Weak`](crate::Hold::Weak),
    /// or [`Hold::Managed`](crate::Hold::Managed) reference handle (incrementing refcount / aliasing).
    CloneRef {
        reference: Box<Expression>,
    },
    /// Downgrades a [`Hold::Shared`](crate::Hold::Shared) reference to a
    /// [`Hold::Weak`](crate::Hold::Weak) reference of `value_type`.
    Downgrade {
        reference: Box<Expression>,
        value_type: ValueType,
    },
    /// Upgrades a [`Hold::Weak`](crate::Hold::Weak) reference to a nullable or
    /// `Optional` [`Hold::Shared`](crate::Hold::Shared) reference of `value_type`.
    Upgrade {
        reference: Box<Expression>,
        value_type: ValueType,
    },
    /// Creates a [`TypeDefinition::Cell`](crate::TypeDefinition::Cell) holding `value`.
    CellNew {
        value: Box<Expression>,
        value_type: ValueType,
    },
    /// Reads the value inside a [`TypeDefinition::Cell`](crate::TypeDefinition::Cell).
    CellGet {
        cell: Box<Expression>,
    },
    /// Writes `value` into a [`TypeDefinition::Cell`](crate::TypeDefinition::Cell), returning `Unit`.
    CellSet {
        cell: Box<Expression>,
        value: Box<Expression>,
    },
    /// Runtime type check (`instanceof`, `is`) returning `Boolean`.
    IsInstance {
        value: Box<Expression>,
        target: ValueType,
    },
    /// Checked runtime downcast (`dynamic_cast`, `as?`, Go type assertion) returning
    /// an `Optional` or nullable reference of `result_type`.
    Downcast {
        value: Box<Expression>,
        target: ValueType,
        result_type: ValueType,
    },
    /// Suspends an async function until `future` resolves to its output value.
    Await {
        future: Box<Expression>,
    },
    /// Yields `value` from a generator function.
    Yield {
        value: Box<Expression>,
    },
    /// Atomic memory operation with explicit [`MemoryOrdering`].
    Atomic {
        op: AtomicOp,
        address: Box<Expression>,
        #[serde(default)]
        value: Option<Box<Expression>>,
        #[serde(default)]
        expected: Option<Box<Expression>>,
        ordering: MemoryOrdering,
        #[serde(default)]
        failure_ordering: Option<MemoryOrdering>,
        value_type: ValueType,
    },
    /// Side-effecting volatile memory read (never eliminated or reordered).
    VolatileLoad {
        value_type: ValueType,
        address: Box<Expression>,
        order: Option<ByteOrder>,
    },
    /// Spawns a concurrent task/thread running `callee(arguments)`, returning a
    /// [`TypeDefinition::ThreadHandle`](crate::TypeDefinition::ThreadHandle) of `result_type`.
    Spawn {
        callee: Box<Expression>,
        arguments: Vec<Expression>,
        result_type: ValueType,
    },
    /// Waits for a [`TypeDefinition::ThreadHandle`](crate::TypeDefinition::ThreadHandle)
    /// to finish and yields its result value.
    Join {
        handle: Box<Expression>,
    },
    /// Creates a new [`TypeDefinition::Channel`](crate::TypeDefinition::Channel) of `value_type`.
    ChannelNew {
        value_type: ValueType,
    },
    /// Sends `value` on a [`TypeDefinition::Channel`](crate::TypeDefinition::Channel), returning `Unit`.
    Send {
        channel: Box<Expression>,
        value: Box<Expression>,
    },
    /// Receives the next value from a [`TypeDefinition::Channel`](crate::TypeDefinition::Channel)
    /// as `result_type` (`Optional<T>` or `T`).
    Receive {
        channel: Box<Expression>,
        result_type: ValueType,
    },
    /// Statically typed tuple literal of [`TypeDefinition::Tuple`](crate::TypeDefinition::Tuple).
    TypedTuple {
        value_type: ValueType,
        elements: Vec<Expression>,
    },
    /// Statically typed map literal of [`TypeDefinition::Mapping`](crate::TypeDefinition::Mapping).
    TypedMap {
        value_type: ValueType,
        entries: Vec<(Expression, Expression)>,
    },
    /// Statically typed set literal of [`TypeDefinition::Set`](crate::TypeDefinition::Set).
    SetLiteral {
        value_type: ValueType,
        elements: Vec<Expression>,
    },
    /// Looks up `key` in a typed [`TypeDefinition::Mapping`](crate::TypeDefinition::Mapping),
    /// returning `result_type` (`Optional<V>`).
    MapGet {
        map: Box<Expression>,
        key: Box<Expression>,
        result_type: ValueType,
    },
    /// Tests whether `key` is present in a typed `Mapping` or `Set`, returning `Boolean`.
    MapContains {
        container: Box<Expression>,
        key: Box<Expression>,
    },
    /// Number of elements in a typed `Mapping`, `Set`, `Tuple`, `String`, or `Bytes`,
    /// as `value_type` (`Integer` or `Fixed`).
    ContainerLen {
        container: Box<Expression>,
        value_type: ValueType,
    },
}
