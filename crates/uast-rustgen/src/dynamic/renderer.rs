use super::enclosing::Enclosing;
use super::weight::{self, HEAVY};
use super::{
    S, array, assign_at, block, boolean, branch, break_, byte_string, call, cast, continue_,
    deeper, err, field, float, function, generic, giving, id, if_, int, let_, let_mut, loop_,
    method, none, not, ok, reference, reference_mut, reference_mut_type, reference_type, ret,
    scoped, some, statement, string, try_, tuple, type_id, unit, unit_type, use_names, use_path,
    while_some,
};
use crate::bail;
use crate::failure::Result;
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Function, Handler, Literal, Program,
    Projection, Statement, ValueType,
};

/// Writes the Rust functions of one program.
pub(super) struct Renderer<'p> {
    program: &'p Program,
    /// The functions written so far.
    items: Vec<S>,
    /// How many blocks have been given functions of their own.
    blocks: usize,
    /// How many loops have been labelled.
    loops: usize,
    /// The loops around the statement being rendered, in the function
    /// being written, outermost first.
    enclosing: Vec<Enclosing>,
    /// Whether a block with no statements was given a function.
    nothing: bool,
    /// How many expressions and parts of expressions have been given
    /// functions of their own.
    parts: usize,
    /// How many functions have been written to add the program's
    /// functions to its code.
    registrations: usize,
    /// How much the statements rendered so far take of the function being
    /// written.
    spent: usize,
    /// How much the expression being rendered takes of the function it is
    /// rendered in, so far.
    weight: usize,
}

/// The most that is rendered in one function before what follows goes to
/// functions of its own. A function's frame holds what every statement in
/// it needs at once when it is built without optimization, about half a
/// kilobyte for each thing done, so this keeps a frame to tens of
/// kilobytes whatever the size of the program.
pub(super) const BUDGET: usize = 64;

/// About the most functions one function hands the rest of its work to.
const FANOUT: usize = 16;

/// The runs `weights` are split into for functions of their own: each no
/// heavier than a function may be, or than a share of the whole when that
/// is more, but for one that is a single heavy thing.
pub(super) fn runs(weights: &[usize]) -> Vec<std::ops::Range<usize>> {
    let total: usize = weights.iter().sum();
    let share = BUDGET.max(total.div_ceil(FANOUT));
    let mut runs = vec![];
    let mut start = 0;
    let mut held = 0;
    for (at, weight) in weights.iter().enumerate() {
        if at > start && held + weight > share {
            runs.push(start..at);
            start = at;
            held = 0;
        }
        held += weight;
    }
    runs.push(start..weights.len());
    runs
}

/// The interpreter, as every written function names it.
fn i(operation: &str, arguments: Vec<S>) -> S {
    method(id("i"), operation, arguments)
}

fn scope() -> S {
    id("scope")
}

fn code() -> S {
    id("code")
}

/// `Value::name(argument)`.
fn made(name: &str, argument: S) -> S {
    call(scoped(&["Value", name]), vec![argument])
}

fn error_kind(name: &str) -> S {
    scoped(&["ErrorKind", name])
}

/// `let scope = &Scope::child(scope);`: what follows runs in a new scope
/// nested in the one before.
fn child_scope() -> S {
    let_(
        "scope",
        reference(call(scoped(&["Scope", "child"]), vec![scope()])),
    )
}

/// The parameters every block's function takes.
fn block_parameters() -> Vec<(&'static str, S)> {
    vec![
        ("i", reference_mut_type(type_id("Interpreter"))),
        ("code", reference_type(generic("Rc", vec![type_id("Code")]))),
        (
            "scope",
            reference_type(generic("Rc", vec![type_id("Scope")])),
        ),
    ]
}

/// `Result<of, Exception>`.
fn result(of: S) -> S {
    generic("Result", vec![of, type_id("Exception")])
}

/// `Vec<of>`.
fn vec_of(of: S) -> S {
    generic("Vec", vec![of])
}

/// `operation`, which can fail, as the value it gives: an error leaves the
/// function, noted as coming from `at` when an expression there holds it.
fn fallible(operation: S, at: Option<u64>) -> S {
    try_(match at {
        Some(at) => method(operation, "at", vec![scope(), int(at.into())]),
        None => operation,
    })
}

/// The value of an expression that cannot fail and reads nothing.
fn constant(e: &Expression) -> Option<S> {
    Some(match &e.kind {
        K::Literal(Literal::Integer(text) | Literal::Fixed { value: text, .. }) => {
            made("Int", int(uast_eval::parse_integer(text)?))
        }
        K::Literal(Literal::Float(text)) => {
            made("Float", float(text.replace('_', "").parse().ok()?))
        }
        K::Literal(Literal::Boolean(b)) => made("Bool", boolean(*b)),
        K::Literal(Literal::String(text)) => made("str", string(text)),
        K::Literal(Literal::Bytes(bytes)) => made("bytes", byte_string(bytes)),
        K::Literal(Literal::Unit) => scoped(&["Value", "None"]),
        K::Zero(ValueType::Integer | ValueType::Fixed { .. }) => made("Int", int(0)),
        K::Zero(ValueType::Float | ValueType::Float32) => made("Float", float(0.0)),
        K::Zero(ValueType::Boolean) => made("Bool", boolean(false)),
        K::Zero(ValueType::String) => made("str", string("")),
        K::Zero(ValueType::Unit | ValueType::Dynamic) => scoped(&["Value", "None"]),
        _ => return None,
    })
}

/// A function's docstring as its source spells it: the string its body
/// starts with.
fn docstring(function: &Function) -> Option<&str> {
    match function.body.first() {
        Some(Statement::Evaluate { value }) => match &value.kind {
            K::Literal(Literal::String(text)) => Some(text),
            _ => None,
        },
        _ => None,
    }
}

impl<'p> Renderer<'p> {
    pub(super) fn new(program: &'p Program) -> Self {
        Self {
            program,
            items: vec![],
            blocks: 0,
            loops: 0,
            enclosing: vec![],
            nothing: false,
            parts: 0,
            registrations: 0,
            spent: 0,
            weight: 0,
        }
    }

    /// The module: what it uses, `code()`, and every function.
    pub(super) fn module(mut self) -> Result<S> {
        let program = self.program;
        self.block_function("body", &program.body, false)?;
        let mut registrations = vec![];
        for (index, function) in program.functions.iter().enumerate() {
            let name = format!("function_{index}");
            self.block_function(&name, &function.body, false)?;
            let mut parameters = vec![];
            for (at, parameter) in function.parameters.iter().enumerate() {
                let default = match &parameter.default {
                    None => none(),
                    Some(default) => {
                        let name = format!("default_{index}_{at}");
                        let value = self.expression(default, None)?;
                        self.items.push(super::function(
                            &name,
                            false,
                            block_parameters(),
                            result(type_id("Value")),
                            block(vec![ok(value)]),
                        ));
                        some(id(&name))
                    }
                };
                parameters.push(tuple(vec![
                    string(&parameter.name),
                    scoped(&["ParameterKind", &format!("{:?}", parameter.kind)]),
                    default,
                ]));
            }
            let weight = 1 + parameters.len();
            let registration = let_(
                "code",
                method(
                    code(),
                    "with_function",
                    vec![
                        string(&function.name),
                        tuple(vec![
                            int(function.span.start.into()),
                            int(function.span.end.into()),
                        ]),
                        reference(array(parameters)),
                        docstring(function).map_or_else(none, |text| some(string(text))),
                        id(&name),
                    ],
                ),
            );
            registrations.push((registration, weight));
        }
        let mut register = vec![let_(
            "code",
            call(scoped(&["Code", "compiled"]), vec![id("body")]),
        )];
        let mut registering = vec![];
        self.registered(registrations, &mut register, &mut registering);
        register.push(code());
        if self.nothing {
            self.items.push(function(
                "nothing",
                false,
                block_parameters(),
                result(type_id("Flow")),
                block(vec![ok(scoped(&["Flow", "Normal"]))]),
            ));
        }
        let mut items = vec![
            use_path(&["std", "rc", "Rc"]),
            use_names(
                "uast_eval",
                &[
                    "Arguments",
                    "BinaryOp",
                    "Class",
                    "Code",
                    "ErrorKind",
                    "Exception",
                    "Flow",
                    "Interpreter",
                    "Map",
                    "ParameterKind",
                    "Scope",
                    "Traced",
                    "UnaryOp",
                    "Value",
                    "ValueType",
                ],
            ),
            function("code", true, vec![], type_id("Code"), block(register)),
        ];
        items.append(&mut registering);
        items.append(&mut self.items);
        Ok(S::node("source_file", items))
    }

    /// Adds to `out` what gives the program's functions to its code:
    /// `registrations`, each the statement that gives one, with how much
    /// it takes. Light enough together, they stand where they are;
    /// otherwise they go in runs to functions of their own, added to
    /// `functions`, each of which is written the same way.
    fn registered(
        &mut self,
        registrations: Vec<(S, usize)>,
        out: &mut Vec<S>,
        functions: &mut Vec<S>,
    ) {
        let weights: Vec<usize> = registrations.iter().map(|(_, weight)| *weight).collect();
        if registrations.len() <= 1 || weights.iter().sum::<usize>() <= BUDGET {
            out.extend(
                registrations
                    .into_iter()
                    .map(|(registration, _)| registration),
            );
            return;
        }
        let mut registrations = registrations.into_iter();
        for run in runs(&weights) {
            self.registrations += 1;
            let name = format!("functions_{}", self.registrations);
            // Before the functions it hands its own to, as it is read.
            let slot = functions.len();
            functions.push(S::node("empty_statement", vec![]));
            let run = registrations.by_ref().take(run.len()).collect();
            let mut body = vec![];
            self.registered(run, &mut body, functions);
            body.push(code());
            functions[slot] = function(
                &name,
                false,
                vec![("code", type_id("Code"))],
                type_id("Code"),
                block(body),
            );
            out.push(let_("code", call(id(&name), vec![code()])));
        }
    }

    /// Writes the function `name` that runs `body`: in the scope it is
    /// given, or in a new one nested in it.
    fn block_function(&mut self, name: &str, body: &[Statement], nested: bool) -> Result<()> {
        // Before the functions of the blocks in it, so the module reads
        // from the top down.
        let slot = self.items.len();
        self.items.push(S::node("empty_statement", vec![]));
        let enclosing = std::mem::take(&mut self.enclosing);
        let spent = std::mem::take(&mut self.spent);
        let weight = std::mem::take(&mut self.weight);
        let mut statements = vec![];
        if nested && !body.is_empty() {
            statements.push(child_scope());
        }
        self.statements(body, &mut statements)?;
        statements.push(ok(scoped(&["Flow", "Normal"])));
        self.enclosing = enclosing;
        self.spent = spent;
        self.weight = weight;
        self.items[slot] = function(
            name,
            false,
            block_parameters(),
            result(type_id("Flow")),
            block(statements),
        );
        Ok(())
    }

    /// A function of its own for a block that must be able to leave on
    /// its own; its name.
    fn helper(&mut self, body: &[Statement], nested: bool) -> Result<String> {
        if body.is_empty() {
            self.nothing = true;
            return Ok("nothing".into());
        }
        self.blocks += 1;
        let name = format!("block_{}", self.blocks);
        self.block_function(&name, body, nested)?;
        Ok(name)
    }

    /// `body` in a new scope nested in the one around it, as a block.
    fn nested(&mut self, body: &[Statement]) -> Result<S> {
        let mut statements = vec![];
        if !body.is_empty() {
            statements.push(child_scope());
            self.statements(body, &mut statements)?;
        }
        Ok(block(statements))
    }

    /// Renders `body` where it stands when the function being written
    /// has room for it. When it has not, the statements go in runs to
    /// functions of their own, called in turn, each of which is rendered
    /// the same way.
    fn statements(&mut self, body: &[Statement], out: &mut Vec<S>) -> Result<()> {
        let weights: Vec<usize> = body.iter().map(weight::of_statement).collect();
        if self.spent + weights.iter().sum::<usize>() <= BUDGET {
            for statement in body {
                self.statement(statement, out)?;
            }
            return Ok(());
        }
        if let [only] = body {
            // One statement is not divided here: the bodies in it are, as
            // each is rendered. It stands in this function unless what
            // came before has taken the function up, as the branches of a
            // long chain of conditions do, one in the next.
            if self.spent == 0 || self.spent + weight::alone(only) <= BUDGET {
                return self.statement(only, out);
            }
            return self.part(body, out);
        }
        for run in runs(&weights) {
            let total: usize = weights[run.clone()].iter().sum();
            let run = &body[run];
            if run.len() == 1 || self.spent + total <= BUDGET {
                // What fits stays here, and one statement is taken as one
                // always is.
                self.statements(run, out)?;
            } else {
                self.part(run, out)?;
            }
        }
        Ok(())
    }

    /// Gives `body` a function of its own and adds to `out` the call of
    /// it, with what is done about how it ended.
    fn part(&mut self, body: &[Statement], out: &mut Vec<S>) -> Result<()> {
        let name = self.helper(body, false)?;
        let mut steps = vec![let_(
            "flow",
            try_(i("block_part", vec![code(), scope(), id(&name)])),
        )];
        self.dispatch(&mut steps);
        out.push(statement(block(steps)));
        self.spent += 1;
        Ok(())
    }

    fn statement(&mut self, s: &Statement, out: &mut Vec<S>) -> Result<()> {
        self.spent += weight::alone(s);
        deeper(|| self.statement_on_stack(s, out))
    }

    fn statement_on_stack(&mut self, s: &Statement, out: &mut Vec<S>) -> Result<()> {
        match s {
            Statement::Let { name, value, .. } => {
                let value = self.expression(value, None)?;
                out.push(statement(method(
                    scope(),
                    "define",
                    vec![string(name), value],
                )));
            }
            Statement::Assign { name, value, .. } => {
                let value = self.expression(value, None)?;
                out.push(statement(method(
                    scope(),
                    "bind",
                    vec![string(name), value],
                )));
            }
            Statement::Set { place, value, .. } => {
                let mut steps = vec![let_("value", self.expression(value, None)?)];
                match place.path.split_last() {
                    None => steps.push(statement(method(
                        scope(),
                        "bind",
                        vec![string(&place.root), id("value")],
                    ))),
                    Some((last, path)) => {
                        steps.push(let_(
                            "target",
                            fallible(i("lookup", vec![string(&place.root), scope()]), None),
                        ));
                        for step in path {
                            let part = match step {
                                Projection::Target => failure(
                                    "Unsupported",
                                    "a reference to a value in memory: the evaluator has no memory",
                                    None,
                                ),
                                Projection::Field(name) => fallible(
                                    i("member", vec![reference(id("target")), string(name)]),
                                    None,
                                ),
                                Projection::Index(index) => giving(
                                    vec![let_("index", self.expression(index, None)?)],
                                    fallible(
                                        i(
                                            "index",
                                            vec![reference(id("target")), reference(id("index"))],
                                        ),
                                        None,
                                    ),
                                ),
                                Projection::TupleIndex(idx) => fallible(
                                    i(
                                        "index",
                                        vec![
                                            reference(id("target")),
                                            reference(made("Int", int(*idx as i128))),
                                        ],
                                    ),
                                    None,
                                ),
                            };
                            steps.push(let_("target", part));
                        }
                        match last {
                            Projection::Target => steps.push(statement(failure(
                                "Unsupported",
                                "a reference to a value in memory: the evaluator has no memory",
                                None,
                            ))),
                            Projection::Field(name) => steps.push(statement(fallible(
                                i(
                                    "set_member",
                                    vec![reference(id("target")), string(name), id("value")],
                                ),
                                None,
                            ))),
                            Projection::Index(index) => {
                                steps.push(let_("index", self.expression(index, None)?));
                                steps.push(statement(fallible(
                                    i(
                                        "set_index",
                                        vec![
                                            reference(id("target")),
                                            reference(id("index")),
                                            id("value"),
                                        ],
                                    ),
                                    None,
                                )));
                            }
                            Projection::TupleIndex(_) => steps.push(statement(failure(
                                "Type",
                                "tuples are immutable in dynamic runtime rendering",
                                None,
                            ))),
                        }
                    }
                }
                out.push(statement(block(steps)));
            }
            Statement::Push { list, value } => {
                out.push(statement(block(vec![
                    let_("list", self.expression(list, None)?),
                    let_("value", self.expression(value, None)?),
                    statement(fallible(
                        i("push", vec![reference(id("list")), id("value")]),
                        None,
                    )),
                ])));
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                let holds = self.expression(condition, None)?;
                let then = self.nested(then_body)?;
                let otherwise = if else_body.is_empty() {
                    None
                } else {
                    Some(self.nested(else_body)?)
                };
                out.push(statement(block(vec![
                    let_("holds", holds),
                    statement(if_(
                        fallible(i("truth", vec![reference(id("holds"))]), None),
                        then,
                        otherwise,
                    )),
                ])));
            }
            Statement::While {
                condition,
                body,
                label,
            } => {
                let rust = self.loop_label();
                let holds = self.expression(condition, None)?;
                self.enclosing.push(Enclosing {
                    label: label.clone(),
                    rust: rust.clone(),
                });
                let body = self.nested(body);
                self.enclosing.pop();
                out.push(statement(loop_(
                    &rust,
                    block(vec![
                        let_("holds", holds),
                        statement(if_(
                            not(fallible(i("truth", vec![reference(id("holds"))]), None)),
                            block(vec![statement(break_(&rust))]),
                            None,
                        )),
                        statement(body?),
                    ]),
                )));
            }
            Statement::ForEach {
                name,
                iterable,
                body,
                label,
            } => {
                let rust = self.loop_label();
                let iterable = self.expression(iterable, None)?;
                let mut round = vec![
                    child_scope(),
                    statement(method(scope(), "define", vec![string(name), id("element")])),
                    // A generator stopped in the body keeps the turn's
                    // scope where the collector counts it.
                    statement(method(id("turns"), "keep", vec![scope()])),
                ];
                self.enclosing.push(Enclosing {
                    label: label.clone(),
                    rust: rust.clone(),
                });
                let rendered = self.statements(body, &mut round);
                self.enclosing.pop();
                rendered?;
                out.push(statement(block(vec![
                    // Moved into the loop's turns: a generator stopped
                    // in the body keeps nothing of it on its stack.
                    let_("iterable", iterable),
                    let_mut("turns", fallible(i("turns", vec![id("iterable")]), None)),
                    statement(while_some(
                        &rust,
                        "element",
                        fallible(i("turn", vec![reference_mut(id("turns"))]), None),
                        block(round),
                    )),
                ])));
            }
            Statement::Return { value } => {
                let value = self.expression(value, None)?;
                out.push(statement(ret(ok(call(
                    scoped(&["Flow", "Return"]),
                    vec![value],
                )))));
            }
            Statement::Print { values } => {
                if values.is_empty() {
                    out.push(statement(method(
                        i("host", vec![]),
                        "print",
                        vec![string("")],
                    )));
                    return Ok(());
                }
                let mut steps = vec![let_mut("parts", call(scoped(&["Vec", "new"]), vec![]))];
                let mut shown = vec![];
                for value in values {
                    shown.push(self.element(value, None, |value| {
                        block(vec![
                            let_("value", value),
                            statement(method(
                                id("parts"),
                                "push",
                                vec![i("display", vec![reference(id("value"))])],
                            )),
                        ])
                    })?);
                }
                self.filled("parts", &vec_of(type_id("String")), shown, &mut steps);
                steps.push(statement(method(
                    i("host", vec![]),
                    "print",
                    vec![reference(method(id("parts"), "join", vec![string(" ")]))],
                )));
                out.push(statement(block(steps)));
            }
            Statement::Assert { condition } => {
                out.push(statement(block(vec![
                    let_("holds", self.expression(condition, None)?),
                    statement(if_(
                        not(fallible(i("truth", vec![reference(id("holds"))]), None)),
                        block(vec![statement(ret(err(i(
                            "error",
                            vec![error_kind("Assertion"), string("assertion failed")],
                        ))))]),
                        None,
                    )),
                ])));
            }
            Statement::Evaluate { value } => {
                let value = self.expression(value, None)?;
                out.push(statement(call(id("drop"), vec![value])));
            }
            Statement::Break { label } => out.push(self.leave(label, true)),
            Statement::Continue { label } => out.push(self.leave(label, false)),
            Statement::Label { .. } => {}
            Statement::Goto { label } => out.push(unsupported(&format!(
                "goto {label}: the evaluator has no jumps"
            ))),
            Statement::Store { .. } => out.push(unsupported(
                "a store to memory: the evaluator has no memory",
            )),
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                let body = self.helper(body, true)?;
                let otherwise = self.helper(else_body, true)?;
                let handle = self.handle(handlers)?;
                let attempt = i(
                    "attempt",
                    vec![code(), scope(), id(&body), id(&otherwise), id(&handle)],
                );
                let mut steps = vec![];
                if finally_body.is_empty() {
                    steps.push(let_("flow", try_(attempt)));
                } else {
                    // The finally body runs however the rest ended, and
                    // what it does on leaving comes before that.
                    steps.push(let_("outcome", attempt));
                    steps.push(statement(self.nested(finally_body)?));
                    steps.push(let_("flow", try_(id("outcome"))));
                }
                self.dispatch(&mut steps);
                out.push(statement(block(steps)));
            }
            Statement::Raise { value: Some(value) } => {
                let at = value.span.start;
                out.push(statement(block(vec![
                    let_("value", self.expression(value, None)?),
                    statement(ret(err(i(
                        "raise",
                        vec![id("value"), int(at.into()), scope()],
                    )))),
                ])));
            }
            Statement::Raise { value: None } => {
                out.push(statement(ret(err(i("raise_again", vec![])))));
            }
            Statement::Remove { container, key } => {
                out.push(statement(block(vec![
                    let_("container", self.expression(container, None)?),
                    let_("key", self.expression(key, None)?),
                    statement(fallible(
                        i(
                            "remove",
                            vec![reference(id("container")), reference(id("key"))],
                        ),
                        None,
                    )),
                ])));
            }
            Statement::Unbind { name } => {
                out.push(statement(fallible(
                    i("unbind", vec![string(name), scope()]),
                    None,
                )));
            }
            Statement::Spread { from, exclude } => {
                let exclude = exclude.iter().map(|name| string(name)).collect();
                out.push(statement(block(vec![
                    let_("from", self.expression(from, None)?),
                    statement(fallible(
                        i(
                            "spread",
                            vec![reference(id("from")), reference(array(exclude)), scope()],
                        ),
                        None,
                    )),
                ])));
            }
            Statement::Match { .. }
            | Statement::Defer { .. }
            | Statement::TypedTry { .. }
            | Statement::TypedRaise { .. }
            | Statement::VolatileStore { .. }
            | Statement::Fence { .. }
            | Statement::MapInsert { .. }
            | Statement::SetInsert { .. }
            | Statement::ContainerRemove { .. }
            | Statement::Select { .. } => {
                out.push(unsupported(
                    "typed semantic statement is compiled via crate lowering, not dynamic runtime",
                ));
            }
        }
        Ok(())
    }

    fn loop_label(&mut self) -> String {
        self.loops += 1;
        format!("l{}", self.loops)
    }

    /// A break or continue: of the Rust loop written for the loop it is
    /// for, or, when that loop is outside the function being written, a
    /// return of what the caller is to do.
    fn leave(&self, label: &Option<String>, breaks: bool) -> S {
        let target = self
            .enclosing
            .iter()
            .rev()
            .find(|around| label.is_none() || *label == around.label);
        statement(match (target, breaks) {
            (Some(around), true) => break_(&around.rust),
            (Some(around), false) => continue_(&around.rust),
            (None, _) => {
                let label = match label {
                    Some(label) => some(call(scoped(&["String", "from"]), vec![string(label)])),
                    None => none(),
                };
                let flow = if breaks { "Break" } else { "Continue" };
                ret(ok(call(scoped(&["Flow", flow]), vec![label])))
            }
        })
    }

    /// What follows a block that ran in a function of its own: `flow`,
    /// how it ended, is acted on here. Each loop around is asked in turn,
    /// innermost first, as each would be on the way out.
    fn dispatch(&self, out: &mut Vec<S>) {
        let mut unlabelled = false;
        for around in self.enclosing.iter().rev() {
            // A break that names no loop is for the innermost one.
            if around.label.is_none() && unlabelled {
                continue;
            }
            unlabelled = true;
            let label = || match &around.label {
                Some(label) => some(string(label)),
                None => none(),
            };
            out.push(statement(if_(
                method(id("flow"), "breaks", vec![label()]),
                block(vec![statement(break_(&around.rust))]),
                None,
            )));
            out.push(statement(if_(
                method(id("flow"), "continues", vec![label()]),
                block(vec![statement(continue_(&around.rust))]),
                None,
            )));
        }
        out.push(statement(if_(
            not(method(id("flow"), "is_normal", vec![])),
            block(vec![statement(ret(ok(id("flow"))))]),
            None,
        )));
    }

    /// The function that handles what a try's body raised: the first of
    /// `handlers` that takes the exception runs, and the exception goes on
    /// when none does. Its name. When the handlers are more than a
    /// function has room to ask, those left over are asked in a function
    /// of their own, written the same way.
    fn handle(&mut self, handlers: &[Handler]) -> Result<String> {
        self.blocks += 1;
        let name = format!("handle_{}", self.blocks);
        let slot = self.items.len();
        self.items.push(S::node("empty_statement", vec![]));
        let enclosing = std::mem::take(&mut self.enclosing);
        let mut statements = vec![];
        let mut held = 0;
        // Whether the exception is still to be given back at the end.
        let mut goes_on = true;
        for (at, handler) in handlers.iter().enumerate() {
            let weight = 3 + handler.matches.as_ref().map_or(0, weight::of_expression);
            if at > 0 && held + weight > BUDGET {
                let rest = self.handle(&handlers[at..])?;
                statements.push(i(
                    "handlers_part",
                    vec![code(), scope(), id("exception"), id(&rest)],
                ));
                goes_on = false;
                break;
            }
            held += weight;
            let body = self.helper(&handler.body, false)?;
            let mut taken = vec![let_(
                "inner",
                call(scoped(&["Scope", "child"]), vec![scope()]),
            )];
            if let Some(name) = &handler.name {
                taken.push(statement(method(
                    id("inner"),
                    "define",
                    vec![
                        string(name),
                        method(field(id("exception"), "value"), "clone", vec![]),
                    ],
                )));
            }
            taken.push(statement(ret(i(
                "run_handler",
                vec![
                    reference(id("exception")),
                    code(),
                    reference(id("inner")),
                    id(&body),
                ],
            ))));
            match &handler.matches {
                Some(matches) => statements.push(statement(block(vec![
                    let_("class", self.expression(matches, None)?),
                    statement(if_(
                        i(
                            "is_instance",
                            vec![
                                reference(field(id("exception"), "value")),
                                reference(id("class")),
                            ],
                        ),
                        block(taken),
                        None,
                    )),
                ]))),
                None => {
                    // No handler after one that takes everything runs.
                    statements.append(&mut taken);
                    goes_on = false;
                    break;
                }
            }
        }
        if goes_on {
            statements.push(err(id("exception")));
        }
        self.enclosing = enclosing;
        let mut parameters = block_parameters();
        parameters.push(("exception", type_id("Exception")));
        self.items[slot] = function(
            &name,
            false,
            parameters,
            result(type_id("Flow")),
            block(statements),
        );
        Ok(name)
    }

    /// `e` as an operand of the operation its parent does: itself when it
    /// is a constant, or the variable `name`, bound to it in `statements`.
    fn operand(
        &mut self,
        statements: &mut Vec<S>,
        name: &str,
        e: &Expression,
        near: Option<u64>,
    ) -> Result<S> {
        if let Some(constant) = constant(e) {
            self.weight += 1;
            return Ok(constant);
        }
        statements.push(let_(name, self.expression(e, near)?));
        Ok(id(name))
    }

    /// The Rust expression that gives what `e` evaluates to. `near` is
    /// where the nearest expression around it that has a place in the file
    /// is, which an error is noted as coming from when `e` has none.
    fn expression(&mut self, e: &Expression, near: Option<u64>) -> Result<S> {
        if let Some(constant) = constant(e) {
            self.weight += 1;
            return Ok(constant);
        }
        let (rendered, parts) =
            self.weighed(|this| deeper(|| this.expression_on_stack(e, near)))?;
        if parts < HEAVY {
            self.weight += parts + 1;
            return Ok(rendered);
        }
        // Too much for the function it is in: a function of its own.
        self.parts += 1;
        let name = format!("value_{}", self.parts);
        self.items.push(function(
            &name,
            false,
            block_parameters(),
            result(type_id("Value")),
            block(vec![ok(rendered)]),
        ));
        self.weight += 1;
        Ok(try_(i("expression_part", vec![code(), scope(), id(&name)])))
    }

    /// What `render` gives, with how much it rendered in the function
    /// being written.
    fn weighed<T>(&mut self, render: impl FnOnce(&mut Self) -> Result<T>) -> Result<(T, usize)> {
        let around = std::mem::take(&mut self.weight);
        let rendered = render(self);
        let own = std::mem::replace(&mut self.weight, around);
        Ok((rendered?, own))
    }

    /// Adds to `out` what fills the collection `name`, of type `of`:
    /// `elements`, each the statements that add one thing to it, with how
    /// much they take. Light enough together, they stand where they are;
    /// otherwise they go in runs to functions of their own, each of which
    /// is filled the same way.
    fn filled(&mut self, name: &str, of: &S, elements: Vec<(Vec<S>, usize)>, out: &mut Vec<S>) {
        // The collection is filled through a reference, as a function it
        // is handed to fills it.
        let mut steps = vec![let_(name, reference_mut(id(name)))];
        self.weight += self.fill(name, of, elements, &mut steps);
        out.push(statement(block(steps)));
    }

    /// [`filled`](Self::filled), given how much of the function being
    /// written was taken.
    fn fill(
        &mut self,
        name: &str,
        of: &S,
        elements: Vec<(Vec<S>, usize)>,
        out: &mut Vec<S>,
    ) -> usize {
        let weights: Vec<usize> = elements.iter().map(|(_, weight)| *weight).collect();
        let total = weights.iter().sum();
        if elements.len() <= 1 || total <= BUDGET {
            out.extend(elements.into_iter().flat_map(|(steps, _)| steps));
            return total;
        }
        let runs = runs(&weights);
        let count = runs.len();
        let mut elements = elements.into_iter();
        for run in runs {
            let run: Vec<_> = elements.by_ref().take(run.len()).collect();
            let mut body = vec![];
            self.fill(name, of, run, &mut body);
            body.push(ok(unit()));
            self.parts += 1;
            let part = format!("part_{}", self.parts);
            let mut parameters = block_parameters();
            parameters.push((name, reference_mut_type(of.clone())));
            self.items.push(function(
                &part,
                false,
                parameters,
                result(unit_type()),
                block(body),
            ));
            out.push(statement(try_(call(
                id(&part),
                vec![id("i"), code(), scope(), id(name)],
            ))));
        }
        count
    }

    /// The statements that add `e` to the collection being filled, which
    /// `add` writes given the Rust for `e`, with how much they take.
    fn element(
        &mut self,
        e: &Expression,
        at: Option<u64>,
        add: impl FnOnce(S) -> S,
    ) -> Result<(Vec<S>, usize)> {
        self.weighed(|this| Ok(vec![statement(add(this.expression(e, at)?))]))
    }

    fn expression_on_stack(&mut self, e: &Expression, near: Option<u64>) -> Result<S> {
        // Values here are dynamic, so a function's address is the function
        // itself and a call through one is a call of it.
        let kind = match &e.kind {
            K::FunctionAddress { name } => Some(K::Function { name: name.clone() }),
            K::CallAddress {
                address, arguments, ..
            } => Some(K::Invoke {
                callee: address.clone(),
                arguments: arguments
                    .iter()
                    .cloned()
                    .map(Argument::Positional)
                    .collect(),
            }),
            _ => None,
        };
        if let Some(kind) = kind {
            let e = Expression { kind, ..e.clone() };
            return self.expression_on_stack(&e, near);
        }
        let at = if e.span.end > 0 {
            Some(e.span.start)
        } else {
            near
        };
        let mut steps = vec![];
        let gives = match &e.kind {
            K::Literal(Literal::Integer(text) | Literal::Fixed { value: text, .. }) => {
                failure("Overflow", &format!("the integer {text}"), at)
            }
            K::Literal(Literal::Float(text)) => failure("Value", &format!("the float {text}"), at),
            // The others are constants.
            K::Literal(_) => bail!("a literal with no value: {e:?}"),
            K::Name(name) => fallible(i("lookup", vec![string(name), scope()]), at),
            K::Binary {
                op: op @ (BinaryOp::And | BinaryOp::Or),
                left,
                right,
            } => {
                steps.push(let_("left", self.expression(left, at)?));
                let truth = fallible(i("truth", vec![reference(id("left"))]), at);
                let right = self.expression(right, at)?;
                if *op == BinaryOp::And {
                    if_(not(truth), branch(id("left")), Some(branch(right)))
                } else {
                    if_(truth, branch(id("left")), Some(branch(right)))
                }
            }
            K::Binary { op, left, right } => {
                let left = self.operand(&mut steps, "left", left, at)?;
                let right = self.operand(&mut steps, "right", right, at)?;
                fallible(
                    i(
                        "binary",
                        vec![
                            scoped(&["BinaryOp", &format!("{op:?}")]),
                            reference(left),
                            reference(right),
                        ],
                    ),
                    at,
                )
            }
            K::Unary { op, operand } => {
                let operand = self.operand(&mut steps, "operand", operand, at)?;
                fallible(
                    i(
                        "unary",
                        vec![scoped(&["UnaryOp", &format!("{op:?}")]), reference(operand)],
                    ),
                    at,
                )
            }
            K::Call {
                function,
                arguments,
            } => {
                self.values(arguments, &mut steps, at)?;
                steps.push(let_(
                    "callee",
                    fallible(i("callee", vec![code(), string(function), scope()]), at),
                ));
                fallible(
                    i(
                        "call",
                        vec![
                            reference(id("callee")),
                            call(scoped(&["Arguments", "new"]), vec![id("values")]),
                        ],
                    ),
                    at,
                )
            }
            K::Convert { to, value } => {
                let to = match to {
                    ValueType::Integer
                    | ValueType::Float
                    | ValueType::Float32
                    | ValueType::Boolean
                    | ValueType::String
                    | ValueType::Bytes
                    | ValueType::Unit
                    | ValueType::Pointer
                    | ValueType::Dynamic => scoped(&["ValueType", &format!("{to:?}")]),
                    ValueType::Fixed { .. }
                    | ValueType::Vector { .. }
                    | ValueType::Aggregate(_)
                    | ValueType::Reference(_)
                    | ValueType::Char
                    | ValueType::Never
                    | ValueType::Float16
                    | ValueType::Float128
                    | ValueType::Decimal { .. }
                    | ValueType::Complex { .. }
                    | ValueType::FloatVector { .. }
                    | ValueType::TypeParam(_) => {
                        bail!("a conversion to {to:?} has no rendering over the runtime")
                    }
                };
                let value = self.operand(&mut steps, "value", value, at)?;
                fallible(i("convert", vec![to, value]), at)
            }
            K::Field { value, field } => {
                let value = self.operand(&mut steps, "value", value, at)?;
                fallible(i("member", vec![reference(value), string(field)]), at)
            }
            K::Index { value, index } => {
                let value = self.operand(&mut steps, "value", value, at)?;
                let index = self.operand(&mut steps, "index", index, at)?;
                fallible(i("index", vec![reference(value), reference(index)]), at)
            }
            K::Record { fields, .. } | K::New { fields, .. } => {
                steps.push(let_mut("map", call(scoped(&["Map", "new"]), vec![])));
                let mut entries = vec![];
                for (name, value) in fields {
                    entries.push(self.element(value, at, |value| {
                        method(id("map"), "insert_str", vec![string(name), value])
                    })?);
                }
                self.filled("map", &type_id("Map"), entries, &mut steps);
                made("map", id("map"))
            }
            K::Array { elements, .. } => {
                // Each element is evaluated in turn; the list then holds
                // the last given for each place, and nothing where none
                // was. Nothing sees the list before then, so it has all
                // its places from the start.
                let places = elements.iter().map(|(place, _)| place + 1).max();
                steps.push(let_mut("values", call(scoped(&["Vec", "new"]), vec![])));
                steps.push(statement(method(
                    id("values"),
                    "resize",
                    vec![int(places.unwrap_or(0).into()), scoped(&["Value", "None"])],
                )));
                let mut placed = vec![];
                for (place, value) in elements {
                    placed
                        .push(self.element(value, at, |value| assign_at("values", *place, value))?);
                }
                self.filled("values", &vec_of(type_id("Value")), placed, &mut steps);
                made("list", id("values"))
            }
            K::Sequence { elements, .. } => self.collected("list", elements, &mut steps, at)?,
            K::Tuple { elements } => self.collected("tuple", elements, &mut steps, at)?,
            K::Length { value, .. } => {
                let of = self.operand(&mut steps, "value", value, at)?;
                made(
                    "Int",
                    cast(
                        fallible(i("length", vec![reference(of)]), at),
                        S::leaf("primitive_type", "i128"),
                    ),
                )
            }
            K::Zero(other) => failure(
                "Unsupported",
                &format!("a zero {other:?}: the evaluator has no memory layouts"),
                at,
            ),
            K::Load { .. }
            | K::Address(_)
            | K::Target { .. }
            | K::Own { .. }
            | K::Repeat { .. }
            | K::Resize { .. }
            | K::Text { .. }
            | K::Measure { .. }
            | K::Count { .. }
            | K::Duplicate { .. }
            | K::Move { .. }
            | K::Borrow { .. } => failure(
                "Unsupported",
                "a memory load or address: the evaluator has no memory",
                at,
            ),
            K::Map { entries } => {
                steps.push(let_mut("map", call(scoped(&["Map", "data"]), vec![])));
                let mut added = vec![];
                for (key, value) in entries {
                    added.push(self.weighed(|this| {
                        let mut entry = vec![];
                        let key = this.operand(&mut entry, "key", key, at)?;
                        let value = this.operand(&mut entry, "value", value, at)?;
                        entry.push(statement(fallible(
                            i("map_entry", vec![id("map"), key, value]),
                            at,
                        )));
                        Ok(vec![statement(block(entry))])
                    })?);
                }
                self.filled("map", &type_id("Map"), added, &mut steps);
                made("map", id("map"))
            }
            K::Function { name } => fallible(i("closure", vec![code(), string(name), scope()]), at),
            K::FunctionAddress { .. } | K::CallAddress { .. } => {
                unreachable!("rewritten above as a function and an invocation")
            }
            K::Invoke { callee, arguments } => {
                steps.push(let_("callee", self.expression(callee, at)?));
                steps.push(let_mut(
                    "arguments",
                    call(scoped(&["Arguments", "default"]), vec![]),
                ));
                let mut given = vec![];
                for argument in arguments {
                    given.push(match argument {
                        Argument::Positional(e) => self.element(e, at, |value| {
                            method(field(id("arguments"), "positional"), "push", vec![value])
                        })?,
                        Argument::Keyword(name, e) => self.element(e, at, |value| {
                            method(
                                field(id("arguments"), "keywords"),
                                "push",
                                vec![tuple(vec![
                                    call(scoped(&["Rc", "from"]), vec![string(name)]),
                                    value,
                                ])],
                            )
                        })?,
                        Argument::Spread(e) => self.element(e, at, |value| {
                            block(vec![
                                let_("value", value),
                                statement(method(
                                    field(id("arguments"), "positional"),
                                    "extend",
                                    vec![fallible(i("elements", vec![reference(id("value"))]), at)],
                                )),
                            ])
                        })?,
                        Argument::SpreadKeywords(e) => self.element(e, at, |value| {
                            block(vec![
                                let_("value", value),
                                statement(fallible(
                                    i(
                                        "spread_keywords",
                                        vec![id("arguments"), reference(id("value"))],
                                    ),
                                    at,
                                )),
                            ])
                        })?,
                    });
                }
                self.filled("arguments", &type_id("Arguments"), given, &mut steps);
                fallible(
                    i("call", vec![reference(id("callee")), id("arguments")]),
                    at,
                )
            }
            K::Conditional {
                condition,
                then_value,
                else_value,
            } => {
                steps.push(let_("condition", self.expression(condition, at)?));
                let then = self.expression(then_value, at)?;
                let otherwise = self.expression(else_value, at)?;
                if_(
                    fallible(i("truth", vec![reference(id("condition"))]), at),
                    branch(then),
                    Some(branch(otherwise)),
                )
            }
            K::Slice {
                value,
                start,
                stop,
                step,
            } => {
                let value = self.operand(&mut steps, "value", value, at)?;
                for (name, bound) in [("start", start), ("stop", stop), ("step", step)] {
                    let bound = match bound {
                        Some(bound) => some(self.expression(bound, at)?),
                        None => none(),
                    };
                    steps.push(let_(name, bound));
                }
                fallible(
                    i(
                        "slice",
                        vec![reference(value), id("start"), id("stop"), id("step")],
                    ),
                    at,
                )
            }
            K::Import { module } => fallible(i("import", vec![string(module)]), at),
            K::Namespace { body } => {
                let body = self.helper(body, false)?;
                fallible(i("namespace", vec![code(), scope(), id(&body)]), at)
            }
            K::Class {
                name,
                bases,
                members,
                constructor,
            } => {
                steps.push(let_mut("bases", call(scoped(&["Vec", "new"]), vec![])));
                let mut based = vec![];
                for base in bases {
                    based.push(self.element(base, at, |given| {
                        block(vec![
                            let_("given", given),
                            statement(fallible(
                                i("class_bases", vec![id("bases"), id("given")]),
                                at,
                            )),
                        ])
                    })?);
                }
                let classes = vec_of(generic("Rc", vec![type_id("Class")]));
                self.filled("bases", &classes, based, &mut steps);
                steps.push(let_("members", self.expression(members, at)?));
                fallible(
                    i(
                        "class",
                        vec![
                            string(name),
                            id("bases"),
                            reference(id("members")),
                            string(constructor),
                        ],
                    ),
                    at,
                )
            }
            K::Assign { name, value } => {
                steps.push(let_("value", self.expression(value, at)?));
                steps.push(statement(method(
                    scope(),
                    "bind",
                    vec![string(name), method(id("value"), "clone", vec![])],
                )));
                id("value")
            }
            K::Bound { name } => made("Bool", i("bound", vec![string(name), scope()])),
            K::CheckedBinary { .. }
            | K::CheckedUnary { .. }
            | K::Variant { .. }
            | K::Some { .. }
            | K::None { .. }
            | K::Closure { .. }
            | K::CallValue { .. }
            | K::Share { .. }
            | K::CloneRef { .. }
            | K::Downgrade { .. }
            | K::Upgrade { .. }
            | K::CellNew { .. }
            | K::CellGet { .. }
            | K::CellSet { .. }
            | K::IsInstance { .. }
            | K::Downcast { .. }
            | K::Await { .. }
            | K::Yield { .. }
            | K::Atomic { .. }
            | K::VolatileLoad { .. }
            | K::Spawn { .. }
            | K::Join { .. }
            | K::ChannelNew { .. }
            | K::Send { .. }
            | K::Receive { .. }
            | K::TypedTuple { .. }
            | K::TypedMap { .. }
            | K::SetLiteral { .. }
            | K::MapGet { .. }
            | K::MapContains { .. }
            | K::ContainerLen { .. } => {
                bail!(
                    "typed semantic expression is compiled via crate lowering, not dynamic runtime"
                )
            }
        };
        Ok(if steps.is_empty() {
            gives
        } else {
            giving(steps, gives)
        })
    }

    /// A list or tuple (`kind`) of `elements`, each evaluated in turn.
    fn collected(
        &mut self,
        kind: &str,
        elements: &[Expression],
        steps: &mut Vec<S>,
        at: Option<u64>,
    ) -> Result<S> {
        self.values(elements, steps, at)?;
        Ok(made(kind, id("values")))
    }

    /// Adds to `steps` what binds `values` to what `elements` give, each
    /// evaluated in turn.
    fn values(
        &mut self,
        elements: &[Expression],
        steps: &mut Vec<S>,
        at: Option<u64>,
    ) -> Result<()> {
        steps.push(let_mut("values", call(scoped(&["Vec", "new"]), vec![])));
        let mut pushed = vec![];
        for element in elements {
            pushed.push(self.element(element, at, |value| {
                method(id("values"), "push", vec![value])
            })?);
        }
        if !pushed.is_empty() {
            self.filled("values", &vec_of(type_id("Value")), pushed, steps);
        }
        Ok(())
    }
}

/// An expression that fails with an error of `kind` when it is evaluated.
fn failure(kind: &str, message: &str, at: Option<u64>) -> S {
    fallible(i("failure", vec![error_kind(kind), string(message)]), at)
}

/// A statement that fails when it is reached: the evaluator has nothing
/// that does what it asks.
fn unsupported(message: &str) -> S {
    statement(ret(err(i(
        "error",
        vec![error_kind("Unsupported"), string(message)],
    ))))
}
