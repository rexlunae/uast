use crate::compiled_function::CompiledFunction;
use crate::{CompiledBlock, CompiledExpression};
use rustc_hash::FxHashMap as HashMap;
use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind, Function, Literal, Parameter, ParameterKind, Program, Statement,
    ValueType,
};

/// A program being run, with its functions found by name.
///
/// The evaluator runs the program's statements, unless the program is a
/// compiled one ([`Code::compiled`]): then Rust functions do what the
/// evaluator would do with its top level and with each function's body, and
/// `program` keeps of each function only what is asked about it while it
/// runs: its name, its parameters, where it is in its file, and its
/// docstring. Whether a parameter of a compiled function has a default is
/// the compiled function's to say; `program` repeats it for what asks about
/// the function, and is only read once the code is made.
pub struct Code {
    program: Program,
    functions: HashMap<String, usize>,
    /// The top level of a compiled program.
    body: Option<CompiledBlock>,
    /// The functions of a compiled program, in the order of `program`'s.
    compiled: Vec<CompiledFunction>,
    /// The value of each literal of the program that has been evaluated,
    /// by where the literal is in `program`: a string is made, and a
    /// number read, once.
    literals: std::cell::RefCell<HashMap<usize, crate::Value>>,
}

impl Code {
    /// The value `literal`, one of this program's own, was last found to
    /// have.
    pub(crate) fn literal_value(&self, literal: &Literal) -> Option<crate::Value> {
        self.literals
            .borrow()
            .get(&(literal as *const Literal as usize))
            .cloned()
    }

    /// Keeps `value` as what `literal`, one of this program's own, is.
    pub(crate) fn keep_literal(&self, literal: &Literal, value: &crate::Value) {
        self.literals
            .borrow_mut()
            .insert(literal as *const Literal as usize, value.clone());
    }

    pub fn new(program: Program) -> Self {
        let program = crate::machine::lower(program);
        let functions = program
            .functions
            .iter()
            .enumerate()
            .map(|(i, f)| (f.name.clone(), i))
            .collect();
        Self {
            program,
            functions,
            body: None,
            compiled: vec![],
            literals: Default::default(),
        }
    }

    /// A compiled program whose top level is `body`. Its functions are
    /// added with [`with_function`](Self::with_function).
    pub fn compiled(body: CompiledBlock) -> Self {
        Self {
            program: Program::default(),
            functions: HashMap::default(),
            body: Some(body),
            compiled: vec![],
            literals: Default::default(),
        }
    }

    /// Adds a function to a compiled program: `name`, at the bytes `span`
    /// of its file, taking `parameters` (each with its default, when it has
    /// one, evaluated at each call that needs it in the call's scope), with
    /// the docstring `doc` as its source spells it, and with `body` for its
    /// statements.
    pub fn with_function(
        mut self,
        name: &str,
        span: (u64, u64),
        parameters: &[(&str, ParameterKind, Option<CompiledExpression>)],
        doc: Option<&str>,
        body: CompiledBlock,
    ) -> Self {
        // What stands for a statement or a default that is compiled, where
        // the program is asked whether there is one.
        let unit = |literal| Expression::new(ExpressionKind::Literal(literal), Span::EMPTY);
        self.functions
            .insert(name.to_string(), self.program.functions.len());
        self.program.functions.push(Function {
            name: name.to_string(),
            parameters: parameters
                .iter()
                .map(|(name, kind, default)| Parameter {
                    default: default.map(|_| unit(Literal::Unit)),
                    kind: *kind,
                    ..Parameter::new(*name, ValueType::Dynamic, Span::EMPTY)
                })
                .collect(),
            return_type: ValueType::Dynamic,
            // A function's docstring is the string its body starts with.
            body: doc
                .map(|doc| Statement::Evaluate {
                    value: unit(Literal::String(doc.to_string())),
                })
                .into_iter()
                .collect(),
            span: Span {
                start: span.0,
                end: span.1,
            },
        });
        self.compiled.push(CompiledFunction {
            body,
            defaults: parameters.iter().map(|(_, _, default)| *default).collect(),
        });
        self
    }

    /// The program: what the evaluator runs, or for a compiled program
    /// what is asked about its functions.
    pub fn program(&self) -> &Program {
        &self.program
    }

    pub fn function(&self, name: &str) -> Option<usize> {
        self.functions.get(name).copied()
    }

    /// The top level, when the program is a compiled one.
    pub(crate) fn compiled_body(&self) -> Option<CompiledBlock> {
        self.body
    }

    /// The function at `index`, when the program is a compiled one.
    pub(crate) fn compiled_function(&self, index: usize) -> Option<&CompiledFunction> {
        self.compiled.get(index)
    }
}
