//! A generic evaluator for `uast-semantic` programs.
//!
//! Any frontend that lowers its language into the semantic IR, including its
//! dynamic layer (maps, tuples, closures, classes, exceptions), can run here.
//! What differs between languages, and everything outside the program, comes
//! from a [`Host`]: built-in names, the members of strings and lists,
//! operators beyond arithmetic, how values print, what exceptions are, and
//! the modules a program imports.

mod access;
mod accessor;
mod arguments;
mod bare_host;
mod binding;
mod bound_method;
mod callee;
mod cell_value;
mod channel_value;
mod class;
mod closure;
mod code;
mod collector;
mod compiled_function;
mod cursor;
mod decimal_value;
mod descriptor;
mod descriptors;
mod edge;
mod error_kind;
mod exception;
mod expressions;
mod fault;
mod flow;
mod generator;
mod handle_value;
mod host;
mod host_state;
mod index_of;
mod inherited;
mod interned;
mod interpreter;
mod kept;
mod key;
mod key_ref;
mod key_view;
mod lazy;
mod live;
mod machine;
mod map;
mod members;
mod module_finder;
mod module_source;
mod names_watch;
mod native;
mod number;
mod object;
mod operators;
mod optional_value;
mod positions;
mod protocol;
mod resolution;
mod resume;
mod resumed;
mod right_turn;
mod schedule;
mod scope;
mod search_step;
mod set;
mod shared_ref;
mod slice_value;
mod slicing;
mod stack;
mod statements;
mod steps;
mod text_index;
mod text_indexes;
mod text_places;
mod traced;
mod tracked;
mod turns;
mod value;
mod variant_value;
mod vars;
mod weak_ref;

pub use access::Access;
pub use accessor::Accessor;
pub use arguments::Arguments;
pub use bare_host::BareHost;
pub use binding::Binding;
pub use bound_method::BoundMethod;
pub use class::Class;
pub use closure::Closure;
pub use code::Code;
pub use compiled_function::{CompiledBlock, CompiledExpression, CompiledHandlers};
pub use cursor::Cursor;
pub use descriptor::Descriptor;
pub use descriptors::{Descriptors, errno};
pub use error_kind::ErrorKind;
pub use exception::Exception;
pub use expressions::parse_integer;
pub use fault::{Fault, Wording};
pub use flow::Flow;
pub use generator::Generator;
pub use host::Host;
pub use host_state::HostState;
pub use index_of::IndexOf;
pub use inherited::Inherited;
pub use interpreter::Interpreter;
pub use kept::Kept;
pub use key::Key;
pub use lazy::Lazy;
pub use map::Map;
pub use module_finder::ModuleFinder;
pub use module_source::ModuleSource;
pub use native::{Native, NativeBody};
pub use object::Object;
pub use protocol::Protocol;
pub use resolution::Resolution;
pub use resume::Resume;
pub use resumed::Resumed;
pub use scope::Scope;
pub use search_step::SearchStep;
pub use set::Set;
pub use slice_value::SliceValue;
pub use steps::Steps;
pub use text_index::TextIndex;
pub use traced::Traced;
pub use turns::Turns;
pub use value::{Value, bytes_repr, equal};

/// The operators and kinds the evaluator's operations are told, for code
/// that calls them.
pub use uast_semantic::{BinaryOp, ParameterKind, UnaryOp, ValueType};

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
