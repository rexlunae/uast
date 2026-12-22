use crate::{
    Expression, Handler, MatchArm, MemoryOrdering, Place, SelectArm, TypedHandler, ValueType,
};
use serde::{Deserialize, Serialize};
use uast_core::{ByteOrder, Span};

/// Blocks have lexical scope. Frontends must lower their source scope rules explicitly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Statement {
    Let {
        name: String,
        value_type: Option<ValueType>,
        value: Expression,
        span: Span,
    },
    Assign {
        name: String,
        value: Expression,
        span: Span,
    },
    /// Writes `value` to part of a variable or global: a field or element,
    /// reached by the place's path.
    Set {
        place: Place,
        value: Expression,
        span: Span,
    },
    /// Adds `value` to the end of `list`, a reference to a list.
    Push {
        list: Expression,
        value: Expression,
    },
    If {
        condition: Expression,
        then_body: Vec<Statement>,
        else_body: Vec<Statement>,
    },
    /// A `label` lets a `Break` or `Continue` in a loop nested inside name this one.
    While {
        condition: Expression,
        body: Vec<Statement>,
        #[serde(default)]
        label: Option<String>,
    },
    Return {
        value: Expression,
    },
    Print {
        values: Vec<Expression>,
    },
    Assert {
        condition: Expression,
    },
    Evaluate {
        value: Expression,
    },
    /// Writes `value` to `address`, a `Pointer`, its bytes in `order`, which is stated
    /// exactly when the value is wider than one byte.
    Store {
        address: Expression,
        value: Expression,
        order: Option<ByteOrder>,
    },
    /// Leaves the innermost loop, or the enclosing one with this label.
    Break {
        label: Option<String>,
    },
    /// Starts the next iteration of the innermost loop, or of the enclosing one with
    /// this label.
    Continue {
        label: Option<String>,
    },
    /// Jumps to the `Label` of this name in the same function body (or the same
    /// top-level body). Names at the label resolve in the scope the label stands in,
    /// so a body that jumps forward should bind what it uses before its first jump.
    Goto {
        label: String,
    },
    Label {
        name: String,
    },
    /// Runs `body` once for each element of `iterable` (a list, tuple, string,
    /// map's keys, or what the host iterates), with `name` bound to it in a
    /// scope of its own.
    ForEach {
        name: String,
        iterable: Expression,
        body: Vec<Statement>,
        #[serde(default)]
        label: Option<String>,
    },
    /// Runs `body`; an exception it raises goes to the first handler that
    /// takes it, or on out when none does. `else_body` runs when `body`
    /// raised nothing, and `finally_body` runs last whatever happened.
    Try {
        body: Vec<Statement>,
        handlers: Vec<Handler>,
        else_body: Vec<Statement>,
        finally_body: Vec<Statement>,
    },
    /// Raises `value` as an exception, or with no value, raises again the
    /// exception being handled.
    Raise {
        value: Option<Expression>,
    },
    /// Removes the entry of `key` from the map `container`, or the element
    /// at index `key` from the list.
    Remove {
        container: Expression,
        key: Expression,
    },
    /// Binds each entry of the map `from` as a variable of the current scope,
    /// except the names in `exclude`.
    Spread {
        from: Expression,
        exclude: Vec<String>,
    },
    /// Leaves the variable `name` without a value: the nearest binding of
    /// it, as an assignment would find it, or a new one in the current scope.
    /// Reading it is then an error until it is bound again, and the variable
    /// stays where it was, so assigning it binds it there again.
    Unbind {
        name: String,
    },
    /// Structured pattern matching / `switch` over `scrutinee`.
    Match {
        scrutinee: Expression,
        arms: Vec<MatchArm>,
    },
    /// Runs `body` in LIFO order on every exit from the enclosing lexical block
    /// (normal completion, `Return`, `Break`, `Continue`, or unwind).
    Defer {
        body: Vec<Statement>,
    },
    /// Statically typed exception handling with typed `handlers` and optional
    /// `finally_body`.
    TypedTry {
        body: Vec<Statement>,
        handlers: Vec<TypedHandler>,
        #[serde(default)]
        finally_body: Vec<Statement>,
    },
    /// Raises a statically typed exception `value`, unwinding enclosing scopes
    /// (running `Defer` blocks and `Finalizer`s).
    TypedRaise {
        value: Expression,
    },
    /// Side-effecting volatile memory write (never eliminated or reordered).
    VolatileStore {
        address: Expression,
        value: Expression,
        order: Option<ByteOrder>,
    },
    /// Hardware/compiler atomic memory fence (`atomic_thread_fence`).
    Fence {
        ordering: MemoryOrdering,
    },
    /// Inserts or updates `(key, value)` in a typed [`Mapping`](crate::TypeDefinition::Mapping).
    MapInsert {
        map: Expression,
        key: Expression,
        value: Expression,
    },
    /// Inserts `value` into a typed [`Set`](crate::TypeDefinition::Set).
    SetInsert {
        set: Expression,
        value: Expression,
    },
    /// Removes `key` from a typed [`Mapping`](crate::TypeDefinition::Mapping) or
    /// [`Set`](crate::TypeDefinition::Set).
    ContainerRemove {
        container: Expression,
        key: Expression,
    },
    /// Concurrent multi-channel select (Go `select`, `tokio::select!`).
    Select {
        arms: Vec<SelectArm>,
        #[serde(default)]
        default_body: Option<Vec<Statement>>,
    },
}
