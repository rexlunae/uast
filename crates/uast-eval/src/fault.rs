//! What an operation of the evaluator failed for.

use crate::{Access, Class, ErrorKind, Interpreter, Value};
use std::fmt;
use std::rc::Rc;
use uast_semantic::{BinaryOp, UnaryOp, ValueType};

/// What an operation failed for, with the values it failed on.
///
/// The evaluator says what went wrong; how that is said is the language's.
/// A host words a fault as its language does and makes the value it raises
/// ([`Host::faults`](crate::Host::faults)); where it has no words of its
/// own, the fault's [`Display`](fmt::Display) is the evaluator's, which
/// names kinds of values as [`Value::kind_name`] does.
#[derive(Clone)]
pub enum Fault {
    /// The sequence `of` has `length` elements and none at `index`.
    Position {
        of: Value,
        index: i128,
        length: usize,
        access: Access,
    },
    /// `index` is no position in the sequence `of`.
    NoPosition { of: Value, index: Value },
    /// `of` has no elements to read, set or remove.
    NoElements { of: Value, access: Access },
    /// `of` has no part between two positions.
    NoSlice { of: Value },
    /// `key` is no key of a map.
    NoKey { key: Value },
    /// The variable `name` is bound nowhere.
    Name { name: String },
    /// A function's own variable `name`, read while it has no value.
    Unbound { name: String },
    /// The variable `name` of an enclosing function, read while it has no
    /// value.
    UnboundFree { name: String },
    /// `of` has no member `name`.
    Member { of: Value, name: String },
    /// `of` is of a kind whose values take no members: `name` cannot be
    /// set.
    NoMembers { of: Value, name: String },
    /// The member `name` of the class of `of` says how it is reached, and
    /// has no way to `access` it.
    Accessor {
        of: Value,
        name: String,
        access: Access,
    },
    /// `callee` is nothing a call can run.
    Call { callee: Value },
    /// `value` has no elements to go through.
    Iterate { value: Value },
    /// `value` gives no next element: it is no iterator.
    Next { value: Value },
    /// Of sources that have to run out together, the one at `place`
    /// (counted from 0) ran out before those ahead of it, or, when
    /// `longer`, had more to give when the first ran out.
    Uneven { place: usize, longer: bool },
    /// `left op right` means nothing for these two.
    Binary {
        op: BinaryOp,
        left: Value,
        right: Value,
    },
    /// `element` is nothing the string or bytes `container` could hold.
    Within { element: Value, container: Value },
    /// `op operand` means nothing for this one.
    Unary { op: UnaryOp, operand: Value },
    /// `op` divides by zero: floats when `float`, integers otherwise.
    Zero { op: BinaryOp, float: bool },
    /// Zero to a negative power.
    ZeroPower,
    /// `value` is nothing of the type `to`.
    Convert { value: Value, to: ValueType },
    /// A call of `function` gave no value for `parameters`, which have no
    /// default: ones given by name only when `named`, and otherwise ones
    /// given by position or by name.
    Missing {
        function: String,
        parameters: Vec<String>,
        named: bool,
    },
    /// A call of `function` gave `given` arguments by position, more than
    /// the `most` it takes that way (`least`, counting only those with no
    /// default), beside `named` arguments for its parameters given by name
    /// only.
    Excess {
        function: String,
        least: usize,
        most: usize,
        given: usize,
        named: usize,
    },
    /// A call of `function` named `keyword`, which is no parameter of it.
    Unexpected { function: String, keyword: String },
    /// A call of `function` gave `parameter` two values: both by name when
    /// `named`, and otherwise one of them by position.
    Repeated {
        function: String,
        parameter: String,
        named: bool,
    },
    /// The class `class` has no constructor, and was given arguments.
    NoArguments { class: Rc<Class> },
    /// What the member `method` an object stands for a whole number with
    /// (Python's `__index__`) gave, `given`, is no integer.
    NotWhole { method: String, given: Value },
    /// `bound`, a bound of a slice, is no whole number.
    SliceBound { bound: Value },
    /// There is no module `name`.
    Module { name: String },
}

/// A language's way with faults: the value it raises for one and the words
/// it has for it, or `None` for a fault it words as the evaluator does. It
/// is given the interpreter, which finds what the words name (the type of
/// a value, as the language calls it).
pub type Wording = fn(&mut Interpreter, &Fault) -> Option<(Value, String)>;

impl Fault {
    /// The kind of error the fault is.
    pub fn kind(&self) -> ErrorKind {
        match self {
            Fault::Position { .. } => ErrorKind::Index,
            Fault::Uneven { .. } => ErrorKind::Value,
            Fault::Name { .. } | Fault::UnboundFree { .. } => ErrorKind::Name,
            Fault::Unbound { .. } => ErrorKind::Unbound,
            Fault::Member { .. } | Fault::NoMembers { .. } | Fault::Accessor { .. } => {
                ErrorKind::Attribute
            }
            Fault::Zero { .. } | Fault::ZeroPower => ErrorKind::ZeroDivision,
            // Text that does not read as the number: a value of the right
            // kind, and a wrong one.
            Fault::Convert {
                value: Value::Str(_),
                to: ValueType::Integer | ValueType::Fixed { .. } | ValueType::Float,
            } => ErrorKind::Value,
            Fault::Module { .. } => ErrorKind::Import,
            Fault::NoPosition { .. }
            | Fault::NoElements { .. }
            | Fault::NoSlice { .. }
            | Fault::NoKey { .. }
            | Fault::Call { .. }
            | Fault::Iterate { .. }
            | Fault::Next { .. }
            | Fault::Binary { .. }
            | Fault::Within { .. }
            | Fault::Unary { .. }
            | Fault::Convert { .. }
            | Fault::Missing { .. }
            | Fault::Excess { .. }
            | Fault::Unexpected { .. }
            | Fault::Repeated { .. }
            | Fault::NoArguments { .. }
            | Fault::NotWhole { .. }
            | Fault::SliceBound { .. } => ErrorKind::Type,
        }
    }
}

/// The evaluator's own words for a fault, for a host that has none.
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Position { index, length, .. } => write!(f, "index {index} of {length}"),
            Fault::NoPosition { index, .. } => {
                write!(f, "an index is an integer, not a {}", index.kind_name())
            }
            Fault::NoElements { of, access } => match access {
                Access::Read => write!(f, "a {} cannot be indexed", of.kind_name()),
                Access::Set => write!(f, "cannot set an element of a {}", of.kind_name()),
                Access::Remove => write!(f, "cannot remove from a {}", of.kind_name()),
            },
            Fault::NoSlice { of } => write!(f, "a {} cannot be sliced", of.kind_name()),
            Fault::NoKey { key } => write!(f, "a {} cannot be a key", key.kind_name()),
            Fault::Name { name } => write!(f, "{name} is not defined"),
            Fault::Unbound { name } => {
                write!(f, "local variable '{name}' referenced before assignment")
            }
            Fault::UnboundFree { name } => write!(
                f,
                "free variable '{name}' referenced before assignment in enclosing scope"
            ),
            Fault::Member { of, name } => {
                write!(f, "a {} has no member {name}", of.kind_name())
            }
            Fault::NoMembers { of, name } => {
                write!(f, "cannot set {name} of a {}", of.kind_name())
            }
            Fault::Accessor { name, access, .. } => match access {
                Access::Read => write!(f, "{name} cannot be read"),
                Access::Set => write!(f, "{name} cannot be set"),
                Access::Remove => write!(f, "{name} cannot be removed"),
            },
            Fault::Call { callee } => match callee {
                Value::Object(object) => {
                    write!(f, "a {} object cannot be called", object.class.name)
                }
                other => write!(f, "a {} cannot be called", other.kind_name()),
            },
            Fault::Iterate { value } => write!(f, "a {} cannot be iterated", value.kind_name()),
            Fault::Next { value } => write!(f, "a {} is not an iterator", value.kind_name()),
            Fault::Uneven { place, longer } => {
                let how = if *longer { "longer" } else { "shorter" };
                write!(f, "source {place} is {how} than those before it")
            }
            Fault::Binary { op, left, right } => write!(
                f,
                "{op:?} of a {} and a {}",
                left.kind_name(),
                right.kind_name()
            ),
            Fault::Within { element, container } => match container {
                Value::Bytes(_) => write!(f, "a {} is never in bytes", element.kind_name()),
                _ => write!(f, "a {} is never in a string", element.kind_name()),
            },
            Fault::Unary { op, operand } => write!(f, "{op:?} of a {}", operand.kind_name()),
            Fault::Zero { .. } => f.write_str("division by zero"),
            Fault::ZeroPower => f.write_str("zero to a negative power"),
            Fault::Convert { value, to } => match (value, to) {
                (Value::Str(text), ValueType::Integer | ValueType::Fixed { .. }) => {
                    write!(f, "{text:?} is not an integer")
                }
                (Value::Str(text), ValueType::Float) => write!(f, "{text:?} is not a float"),
                (other, to) => write!(f, "a {} as {to:?}", other.kind_name()),
            },
            Fault::Missing {
                function,
                parameters,
                ..
            } => write!(f, "{function} needs the argument {}", parameters.join(", ")),
            Fault::Excess { function, .. } => {
                write!(f, "{function} was given too many arguments")
            }
            Fault::Unexpected { function, keyword } => {
                write!(f, "{function} has no parameter {keyword}")
            }
            Fault::Repeated {
                function,
                parameter,
                ..
            } => write!(f, "{function} got the argument {parameter} twice"),
            Fault::NoArguments { class } => write!(f, "{} takes no arguments", class.name),
            Fault::NotWhole { method, given } => {
                write!(f, "{method} gave a {}, not an integer", given.kind_name())
            }
            Fault::SliceBound { bound } => {
                write!(
                    f,
                    "a slice bound is an integer, not a {}",
                    bound.kind_name()
                )
            }
            Fault::Module { name } => write!(f, "no module named {name}"),
        }
    }
}
