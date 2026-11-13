use crate::{Code, Exception, Flow, Interpreter, Scope, Value};
use std::rc::Rc;

/// A block of statements compiled to Rust: a function that does, in the
/// scope it is given, what the evaluator does with the statements. A
/// function's body is given the scope of the call, with the arguments bound;
/// a program's top level is given the scope that keeps what it binds.
pub type CompiledBlock = fn(&mut Interpreter, &Rc<Code>, &Rc<Scope>) -> Result<Flow, Exception>;

/// An expression compiled to Rust: a function that gives, in the scope it
/// is given, the value the evaluator gives for the expression.
pub type CompiledExpression =
    fn(&mut Interpreter, &Rc<Code>, &Rc<Scope>) -> Result<Value, Exception>;

/// The handlers of a try statement compiled to Rust: a function that gives
/// the exception it is handed to the first handler that takes it and runs
/// that handler, or gives the exception back when none takes it.
pub type CompiledHandlers =
    fn(&mut Interpreter, &Rc<Code>, &Rc<Scope>, Exception) -> Result<Flow, Exception>;

/// A function of a compiled program: what runs in place of its statements.
pub(crate) struct CompiledFunction {
    pub(crate) body: CompiledBlock,
    /// The default of each of its parameters that has one, in the order of
    /// the parameters.
    pub(crate) defaults: Vec<Option<CompiledExpression>>,
}
