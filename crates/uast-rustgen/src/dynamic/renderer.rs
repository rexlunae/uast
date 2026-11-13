use super::enclosing::Enclosing;
use super::{
    S, array, block, boolean, branch, break_, byte_string, call, cast, continue_, err, field,
    float, function, generic, giving, id, if_, int, let_, let_mut, loop_, method, none, not, ok,
    reference, reference_mut, reference_type, ret, scoped, some, statement, string, try_, tuple,
    type_id, use_names, use_path, while_some,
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
}

/// Runs `f`, which renders what a program nests in something else, on
/// more stack when little is left: a program nests as deeply as it likes.
fn deeper<R>(f: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(256 * 1024, 4 * 1024 * 1024, f)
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
        (
            "i",
            S::node(
                "reference_type",
                vec![
                    super::tok("&"),
                    S::leaf("mutable_specifier", "mut"),
                    type_id("Interpreter").at("type"),
                ],
            ),
        ),
        ("code", reference_type(generic("Rc", vec![type_id("Code")]))),
        (
            "scope",
            reference_type(generic("Rc", vec![type_id("Scope")])),
        ),
    ]
}

/// `Result<of, Exception>`.
fn result(of: &str) -> S {
    generic("Result", vec![type_id(of), type_id("Exception")])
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
        K::Zero(ValueType::Float) => made("Float", float(0.0)),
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
        }
    }

    /// The module: what it uses, `code()`, and every function.
    pub(super) fn module(mut self) -> Result<S> {
        let program = self.program;
        self.block_function("body", &program.body, false)?;
        let mut register = vec![let_(
            "code",
            call(scoped(&["Code", "compiled"]), vec![id("body")]),
        )];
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
                            result("Value"),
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
            register.push(let_(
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
            ));
        }
        register.push(code());
        if self.nothing {
            self.items.push(function(
                "nothing",
                false,
                block_parameters(),
                result("Flow"),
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
        items.append(&mut self.items);
        Ok(S::node("source_file", items))
    }

    /// Writes the function `name` that runs `body`: in the scope it is
    /// given, or in a new one nested in it.
    fn block_function(&mut self, name: &str, body: &[Statement], nested: bool) -> Result<()> {
        // Before the functions of the blocks in it, so the module reads
        // from the top down.
        let slot = self.items.len();
        self.items.push(S::node("empty_statement", vec![]));
        let enclosing = std::mem::take(&mut self.enclosing);
        let mut statements = vec![];
        if nested && !body.is_empty() {
            statements.push(child_scope());
        }
        self.statements(body, &mut statements)?;
        statements.push(ok(scoped(&["Flow", "Normal"])));
        self.enclosing = enclosing;
        self.items[slot] = function(
            name,
            false,
            block_parameters(),
            result("Flow"),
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

    fn statements(&mut self, body: &[Statement], out: &mut Vec<S>) -> Result<()> {
        for statement in body {
            self.statement(statement, out)?;
        }
        Ok(())
    }

    fn statement(&mut self, s: &Statement, out: &mut Vec<S>) -> Result<()> {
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
                            };
                            steps.push(let_("target", part));
                        }
                        match last {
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
                ];
                self.enclosing.push(Enclosing {
                    label: label.clone(),
                    rust: rust.clone(),
                });
                let rendered = self.statements(body, &mut round);
                self.enclosing.pop();
                rendered?;
                out.push(statement(block(vec![
                    let_("iterable", iterable),
                    let_mut(
                        "steps",
                        fallible(i("steps", vec![reference(id("iterable"))]), None),
                    ),
                    statement(while_some(
                        &rust,
                        "element",
                        fallible(i("step", vec![reference_mut(id("steps"))]), None),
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
                for value in values {
                    steps.push(statement(block(vec![
                        let_("value", self.expression(value, None)?),
                        statement(method(
                            id("parts"),
                            "push",
                            vec![i("display", vec![reference(id("value"))])],
                        )),
                    ])));
                }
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
    /// when none does. Its name.
    fn handle(&mut self, handlers: &[Handler]) -> Result<String> {
        self.blocks += 1;
        let name = format!("handle_{}", self.blocks);
        let slot = self.items.len();
        self.items.push(S::node("empty_statement", vec![]));
        let enclosing = std::mem::take(&mut self.enclosing);
        let mut statements = vec![];
        let mut takes_all = false;
        for handler in handlers {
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
                    takes_all = true;
                    break;
                }
            }
        }
        if !takes_all {
            statements.push(err(id("exception")));
        }
        self.enclosing = enclosing;
        let mut parameters = block_parameters();
        parameters.push(("exception", type_id("Exception")));
        self.items[slot] = function(&name, false, parameters, result("Flow"), block(statements));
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
            return Ok(constant);
        }
        deeper(|| self.expression_on_stack(e, near))
    }

    fn expression_on_stack(&mut self, e: &Expression, near: Option<u64>) -> Result<S> {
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
                steps.push(let_mut("values", call(scoped(&["Vec", "new"]), vec![])));
                for argument in arguments {
                    let argument = self.expression(argument, at)?;
                    steps.push(statement(method(id("values"), "push", vec![argument])));
                }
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
                    | ValueType::Boolean
                    | ValueType::String
                    | ValueType::Bytes
                    | ValueType::Unit
                    | ValueType::Pointer
                    | ValueType::Dynamic => scoped(&["ValueType", &format!("{to:?}")]),
                    ValueType::Fixed { .. } | ValueType::Aggregate(_) | ValueType::Reference(_) => {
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
                for (name, value) in fields {
                    let value = self.expression(value, at)?;
                    steps.push(statement(method(
                        id("map"),
                        "insert_str",
                        vec![string(name), value],
                    )));
                }
                made("map", id("map"))
            }
            K::Array { elements, .. } => {
                // Each element is evaluated in turn; the list then holds
                // the last given for each place, and nothing where none
                // was.
                let mut places: Vec<Option<String>> = vec![];
                for (n, (place, value)) in elements.iter().enumerate() {
                    let name = format!("element_{n}");
                    steps.push(let_(&name, self.expression(value, at)?));
                    let place = *place as usize;
                    if places.len() <= place {
                        places.resize(place + 1, None);
                    }
                    places[place] = Some(name);
                }
                let places = places
                    .iter()
                    .map(|place| match place {
                        Some(name) => id(name),
                        None => scoped(&["Value", "None"]),
                    })
                    .collect();
                made("list", call(scoped(&["Vec", "from"]), vec![array(places)]))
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
            K::Load { .. } | K::Address(_) => failure(
                "Unsupported",
                "a memory load or address: the evaluator has no memory",
                at,
            ),
            K::Map { entries } => {
                steps.push(let_mut("map", call(scoped(&["Map", "data"]), vec![])));
                for (key, value) in entries {
                    let mut entry = vec![];
                    let key = self.operand(&mut entry, "key", key, at)?;
                    let value = self.operand(&mut entry, "value", value, at)?;
                    entry.push(statement(fallible(
                        i("map_entry", vec![reference_mut(id("map")), key, value]),
                        at,
                    )));
                    steps.push(statement(block(entry)));
                }
                made("map", id("map"))
            }
            K::Function { name } => fallible(i("closure", vec![code(), string(name), scope()]), at),
            K::Invoke { callee, arguments } => {
                steps.push(let_("callee", self.expression(callee, at)?));
                steps.push(let_mut(
                    "arguments",
                    call(scoped(&["Arguments", "default"]), vec![]),
                ));
                for argument in arguments {
                    steps.push(statement(match argument {
                        Argument::Positional(e) => method(
                            field(id("arguments"), "positional"),
                            "push",
                            vec![self.expression(e, at)?],
                        ),
                        Argument::Keyword(name, e) => method(
                            field(id("arguments"), "keywords"),
                            "push",
                            vec![tuple(vec![
                                call(scoped(&["Rc", "from"]), vec![string(name)]),
                                self.expression(e, at)?,
                            ])],
                        ),
                        Argument::Spread(e) => block(vec![
                            let_("value", self.expression(e, at)?),
                            statement(method(
                                field(id("arguments"), "positional"),
                                "extend",
                                vec![fallible(i("elements", vec![reference(id("value"))]), at)],
                            )),
                        ]),
                        Argument::SpreadKeywords(e) => block(vec![
                            let_("value", self.expression(e, at)?),
                            statement(fallible(
                                i(
                                    "spread_keywords",
                                    vec![reference_mut(id("arguments")), reference(id("value"))],
                                ),
                                at,
                            )),
                        ]),
                    }));
                }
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
                for base in bases {
                    steps.push(statement(block(vec![
                        let_("given", self.expression(base, at)?),
                        statement(fallible(
                            i("class_bases", vec![reference_mut(id("bases")), id("given")]),
                            at,
                        )),
                    ])));
                }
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
        steps.push(let_mut("values", call(scoped(&["Vec", "new"]), vec![])));
        for element in elements {
            let element = self.expression(element, at)?;
            steps.push(statement(method(id("values"), "push", vec![element])));
        }
        Ok(made(kind, id("values")))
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
