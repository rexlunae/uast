use crate::{Expression, Place, ValueType};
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
}
