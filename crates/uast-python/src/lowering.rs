//! Python statements into the semantic IR's dynamic layer.

use crate::function_frame::FunctionFrame;
use crate::intrinsic::Intrinsic;
use crate::ir::*;
use crate::library::exception_class::ExceptionClass;
use crate::locals::Locals;
use crate::loop_frame::LoopFrame;
use crate::namespace_names::NamespaceNames;
use crate::source_tree::SourceTree;
use crate::{Error, ModuleInfo};
use uast_core::{NodeId, Span, Tree};
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Function, Handler, Literal, Parameter,
    ParameterKind, Place, Program, Projection, Statement, UnaryOp, ValueType,
};

pub(crate) type R<T> = Result<T, Error>;

/// Lowers one parsed file.
pub(crate) struct Lowering<'a> {
    pub t: SourceTree<'a>,
    pub info: &'a ModuleInfo,
    pub functions: Vec<Function>,
    pub frames: Vec<FunctionFrame>,
    /// The names of the bodies being lowered, innermost last.
    pub namespaces: Vec<NamespaceNames>,
    /// The name holding a generator expression's first iterable, which is
    /// evaluated where the generator is made, for its first loop to use.
    pub held_iterable: Option<String>,
    /// Names the top level of source run in place declares `global`.
    pub top_globals: Vec<String>,
    /// The classes and functions the code being lowered is inside,
    /// outermost first, as a qualified name has them: a class by its name,
    /// a function by its name and `<locals>`.
    pub within: Vec<String>,
    counter: usize,
}

/// Runs `f`, which lowers what is nested in something else, on more stack
/// when little is left: source nests as deeply as it likes, and a sum of a
/// thousand terms is a thousand deep.
pub(crate) fn deeper<T>(f: impl FnOnce() -> T) -> T {
    stacker::maybe_grow(256 * 1024, 4 * 1024 * 1024, f)
}

/// Lowers a Python module's tree into a program whose top level runs the
/// module. Constructs Python has that the lowering does not carry out (such
/// as `match`, `await` and generators that are resumed) are errors.
pub fn lower(tree: &Tree, source: &str, info: &ModuleInfo) -> Result<Program, Error> {
    let t = SourceTree { tree, source };
    let module = tree.body().unwrap_or(tree.root());
    let mut lowering = Lowering {
        t,
        info,
        functions: vec![],
        frames: vec![FunctionFrame::default()],
        namespaces: vec![],
        held_iterable: None,
        top_globals: vec![],
        within: vec![],
        counter: 0,
    };
    let span = t.span(module);
    let statements = t.children(module);
    // As in Python, a module's docstring is its `__doc__`.
    let doc = match lowering.docstring(&statements)? {
        Some(doc) => string(&doc, span),
        None => none(span),
    };
    if info.in_place {
        // The names it assigns, and those its functions declare global,
        // are made where they are missing: those already there are kept.
        let found = Locals::of(t, &statements);
        lowering.top_globals = found.outer.iter().cloned().collect();
        let names = found.assigned;
        let missing = names.iter().map(|n| string(n, span)).collect();
        let globals = Locals::globals(t, &statements)
            .iter()
            .map(|n| string(n, span))
            .collect();
        // locals() and dir() here are what the scope holds when they run,
        // which this source alone does not tell. Names declared global are
        // made in the globals' scope, which is this one at a module's top
        // level and the one around it in a class body.
        let mut body = vec![
            Statement::Evaluate {
                value: run(Intrinsic::DeclareMissing, missing, span),
            },
            Statement::Evaluate {
                value: run(Intrinsic::DeclareGlobalMissing, globals, span),
            },
        ];
        body.extend(lowering.statements(&statements)?);
        return Ok(Program {
            functions: lowering.functions,
            body,
            ..Program::default()
        });
    }
    let mut body = vec![
        let_("__name__", string(&info.name, span), span),
        // A namespace package has no file.
        let_(
            "__file__",
            if info.file.is_empty() {
                none(span)
            } else {
                string(&info.file, span)
            },
            span,
        ),
        let_("__package__", string(&info.package, span), span),
        let_("__doc__", doc, span),
    ];
    let mut names: Vec<String> = ["__name__", "__file__", "__package__", "__doc__"]
        .iter()
        .map(|n| n.to_string())
        .collect();
    // A package's submodules are found in the folder (or the folder in an
    // archive) its `__init__.py` is in.
    if !info.file.is_empty()
        && info.package == info.name
        && let Some((folder, _)) = info.file.rsplit_once('/')
    {
        let folders = run(Intrinsic::List, vec![string(folder, span)], span);
        body.push(let_("__path__", folders, span));
        names.push("__path__".to_string());
    }
    // A module that assigns one of the names above (`__doc__ = ...`) reads
    // what was set here until it does, so those names are not made unbound.
    // `__path__` is among them only for a package.
    let preset = names.clone();
    let assigned = Locals::of(t, &statements).assigned;
    for name in &assigned {
        if !preset.contains(name) {
            body.extend(declare(name, span));
        }
    }
    names.extend(assigned);
    lowering.namespaces.push(NamespaceNames {
        names,
        ..NamespaceNames::default()
    });
    // A name a function declares `global` is the module's, though only the
    // function assigns it.
    for global in Locals::globals(t, &statements) {
        if !preset.contains(&global) {
            body.extend(declare(&global, span));
        }
    }
    body.extend(lowering.statements(&statements)?);
    Ok(Program {
        functions: lowering.functions,
        body,
        ..Program::default()
    })
}

impl Lowering<'_> {
    /// The docstring a module's or class's body starts with: string
    /// literals, adjacent or in parentheses, none of them formatted
    /// (`f"..."`) or bytes.
    fn docstring(&mut self, body: &[NodeId]) -> Result<Option<String>, Error> {
        let t = self.t;
        match body.first() {
            Some(&first) if t.kind(first) == "expression_statement" => {
                match t.children(first)[..] {
                    [only] => self.docstring_text(only),
                    _ => Ok(None),
                }
            }
            _ => Ok(None),
        }
    }

    fn docstring_text(&mut self, n: NodeId) -> Result<Option<String>, Error> {
        let t = self.t;
        match t.kind(n) {
            "string" => {
                let text = t.text(n);
                let prefix = &text[..text.find(['"', '\'']).unwrap_or(0)];
                if prefix.contains(['f', 'F', 'b', 'B', 't', 'T']) {
                    return Ok(None);
                }
                Ok(match self.expression(n)?.kind {
                    K::Literal(Literal::String(s)) => Some(s),
                    _ => None,
                })
            }
            "concatenated_string" => {
                let mut whole = String::new();
                for part in t.children(n) {
                    match self.docstring_text(part)? {
                        Some(text) => whole.push_str(&text),
                        None => return Ok(None),
                    }
                }
                Ok(Some(whole))
            }
            "parenthesized_expression" => match t.children(n)[..] {
                [inner] => self.docstring_text(inner),
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }
}

/// The module `module` imported, with each package above it given it as a
/// member.
fn module_value(module: &str, span: Span) -> Expression {
    if module.contains('.') {
        run(Intrinsic::ImportDotted, vec![string(module, span)], span)
    } else {
        import(module, span)
    }
}

/// Makes `name` a variable of the current scope with no value yet: reading
/// it before it is assigned is an error, as in Python, and assigning it
/// binds it here rather than in an enclosing scope.
fn declare(name: &str, span: Span) -> [Statement; 2] {
    [
        let_(name, none(span), span),
        Statement::Unbind {
            name: name.to_string(),
        },
    ]
}

impl<'a> Lowering<'a> {
    pub fn fresh(&mut self, base: &str) -> String {
        self.counter += 1;
        format!("${base}{}", self.counter)
    }

    /// The qualified name of what is called `name` where the code being
    /// lowered is: `Class.method`, `outer.<locals>.inner`.
    pub(crate) fn qualified(&self, name: &str) -> String {
        let mut path = self.within.join(".");
        if !path.is_empty() {
            path.push('.');
        }
        path + name
    }

    /// Runs `lower` on the body of the function `name`, inside which a
    /// name is that function's local.
    pub(crate) fn inside<T>(&mut self, name: &str, lower: impl FnOnce(&mut Self) -> T) -> T {
        let outside = self.within.len();
        self.within
            .extend([name.to_string(), "<locals>".to_string()]);
        let lowered = lower(self);
        self.within.truncate(outside);
        lowered
    }

    pub fn frame(&mut self) -> &mut FunctionFrame {
        self.frames.last_mut().expect("a frame")
    }

    /// `name` as Python reads it written in a class: a private name
    /// (`__x`, not `__x__`) is the class's own, `_Class__x`.
    pub(crate) fn mangled(&mut self, name: &str) -> String {
        let class = self.frame().class.clone();
        match class {
            Some(class)
                if name.starts_with("__")
                    && !name.ends_with("__")
                    && !class.trim_start_matches('_').is_empty() =>
            {
                format!("_{}{name}", class.trim_start_matches('_'))
            }
            _ => name.to_string(),
        }
    }

    pub fn error(&self, n: NodeId, message: &str) -> Error {
        self.t.error(n, message)
    }

    fn unsupported(&self, n: NodeId) -> Error {
        self.error(
            n,
            &format!("{} is not supported by the Python lowering", self.t.kind(n)),
        )
    }

    pub fn statements(&mut self, nodes: &[NodeId]) -> R<Vec<Statement>> {
        let mut out = vec![];
        for &n in nodes {
            out.extend(self.statement(n)?);
        }
        Ok(out)
    }

    /// The statements of a `block` (or a single statement standing for one).
    pub fn block(&mut self, n: NodeId) -> R<Vec<Statement>> {
        if self.t.kind(n) == "block" {
            let children = self.t.children(n);
            self.statements(&children)
        } else {
            self.statement(n)
        }
    }

    fn statement(&mut self, n: NodeId) -> R<Vec<Statement>> {
        deeper(|| self.statement_on_stack(n))
    }

    fn statement_on_stack(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        Ok(match t.kind(n) {
            "expression_statement" => {
                let mut out = vec![];
                for c in t.children(n) {
                    out.extend(self.expression_statement(c)?);
                }
                out
            }
            "pass_statement"
            | "future_import_statement"
            | "global_statement"
            | "nonlocal_statement" => vec![],
            "if_statement" => vec![self.if_statement(n)?],
            "while_statement" => self.while_statement(n)?,
            "for_statement" => self.for_statement(n)?,
            "try_statement" => vec![self.try_statement(n)?],
            "with_statement" => self.with_statement(n)?,
            "match_statement" => self.match_statement(n)?,
            "function_definition" => self.function_definition(n, vec![])?,
            "class_definition" => self.class_definition(n, vec![])?,
            "decorated_definition" => {
                let mut decorators = vec![];
                for d in t.children(n) {
                    if t.kind(d) == "decorator" {
                        let inner = t.children(d)[0];
                        decorators.push(self.expression(inner)?);
                    }
                }
                let definition = t.required(n, "definition")?;
                match t.kind(definition) {
                    "function_definition" => self.function_definition(definition, decorators)?,
                    "class_definition" => self.class_definition(definition, decorators)?,
                    _ => return Err(self.unsupported(definition)),
                }
            }
            "return_statement" => {
                let value = match t.children(n).first() {
                    Some(&v) => self.expression(v)?,
                    None => none(span),
                };
                vec![Statement::Return { value }]
            }
            "break_statement" => {
                let mut out = vec![];
                if let Some(Some(flag)) = self.frame().loops.last().map(|l| l.broke.clone()) {
                    out.push(assign(
                        &flag,
                        e(K::Literal(Literal::Boolean(true)), span),
                        span,
                    ));
                }
                out.push(Statement::Break { label: None });
                out
            }
            "continue_statement" => vec![Statement::Continue { label: None }],
            "raise_statement" => {
                let mut value = match t.unfielded(n).first() {
                    Some(&v) => Some(self.expression(v)?),
                    None => None,
                };
                // `raise value from cause`: the exception records its cause.
                if let Some(cause) = t.field(n, "cause")
                    && let Some(raised) = value.take()
                {
                    let cause = self.expression(cause)?;
                    value = Some(run(Intrinsic::RaiseFrom, vec![raised, cause], span));
                }
                vec![Statement::Raise { value }]
            }
            "assert_statement" => {
                let children = t.children(n);
                let condition = self.expression(children[0])?;
                let mut arguments = vec![];
                if let Some(&message) = children.get(1) {
                    arguments.push(self.expression(message)?);
                }
                vec![Statement::If {
                    condition: e(
                        K::Unary {
                            op: uast_semantic::UnaryOp::Not,
                            operand: Box::new(condition),
                        },
                        span,
                    ),
                    then_body: vec![Statement::Raise {
                        value: Some(call(ExceptionClass::AssertionError.name(), arguments, span)),
                    }],
                    else_body: vec![],
                }]
            }
            "delete_statement" => {
                // `del a, (b, [c])` deletes each target, however grouped.
                let mut out = vec![];
                let mut targets: Vec<NodeId> = t.children(n).into_iter().rev().collect();
                while let Some(target) = targets.pop() {
                    match t.kind(target) {
                        "expression_list"
                        | "tuple"
                        | "list"
                        | "parenthesized_expression"
                        | "pattern_list"
                        | "tuple_pattern"
                        | "list_pattern" => {
                            targets.extend(t.children(target).into_iter().rev());
                        }
                        _ => out.push(self.delete(target)?),
                    }
                }
                out
            }
            "import_statement" => self.import_statement(n)?,
            "import_from_statement" => self.import_from_statement(n)?,
            "print_statement" | "exec_statement" => {
                return Err(self.error(n, "Python 2 syntax is not supported"));
            }
            _ => return Err(self.unsupported(n)),
        })
    }

    fn expression_statement(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        Ok(match t.kind(n) {
            "assignment" => self.assignment(n)?,
            "augmented_assignment" => self.augmented_assignment(n)?,
            "yield" => vec![Statement::Evaluate {
                value: self.yield_expression(n)?,
            }],
            _ => vec![Statement::Evaluate {
                value: self.expression(n)?,
            }],
        })
    }

    /// `yield value` or `yield from iterable`: the generator gives the
    /// value (or each the iterable gives) and stops until it is resumed,
    /// and the expression is what it is resumed with.
    pub(crate) fn yield_expression(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        if !self.frame().generator {
            return Err(self.error(n, "yield outside a function"));
        }
        let delegated = t.all_children(n).iter().any(|&c| t.kind(c) == "from");
        let value = match t.children(n).first() {
            Some(&v) => self.expression(v)?,
            None => none(span),
        };
        Ok(run(
            if delegated {
                Intrinsic::YieldFrom
            } else {
                Intrinsic::Yield
            },
            vec![value],
            span,
        ))
    }

    /// `target op= value`, as Python does it: the target's object and key
    /// are evaluated once, before the value, and what the target is then
    /// is what the operator's built-in gives ([`in_place`]), which changes
    /// the target's value where it is when its type does.
    fn augmented_assignment(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let operator = t.text(t.required(n, "operator")?);
        let op = binary_op(operator.trim_end_matches('='));
        let mut target = t.required(n, "left")?;
        while t.kind(target) == "parenthesized_expression" {
            target = t.children(target)[0];
        }
        let right = t.required(n, "right")?;
        let mut out = vec![];
        // What the target is then, given the expression reading it now.
        let then = |this: &mut Self, current: Expression| -> R<Expression> {
            let value = this.expression(right)?;
            op.and_then(|op| in_place(op, current, value, span))
                .ok_or_else(|| this.error(n, &format!("the operator {operator}")))
        };
        match t.kind(target) {
            "identifier" => {
                let current = self.expression(target)?;
                let value = then(self, current)?;
                out.extend(self.assign_to(target, value)?);
            }
            "attribute" => {
                let object = self.expression(t.required(target, "object")?)?;
                let object = self.hold("target", object, span, &mut out);
                let attribute = self.mangled(t.text(t.required(target, "attribute")?));
                let value = then(self, field(name(&object, span), &attribute, span))?;
                let place = Place {
                    root: object,
                    path: vec![Projection::Field(attribute)],
                };
                out.push(Statement::Set { place, value, span });
            }
            "subscript" if self.sliced(target) => {
                let container = self.expression(t.required(target, "value")?)?;
                let container = self.hold("target", container, span, &mut out);
                let bounds = self.slice_bounds(t.fields(target, "subscript")[0])?;
                let [start, stop, step] =
                    bounds.map(|bound| name(&self.hold("key", bound, span, &mut out), span));
                let current = e(
                    K::Slice {
                        value: Box::new(name(&container, span)),
                        start: Some(Box::new(start.clone())),
                        stop: Some(Box::new(stop.clone())),
                        step: Some(Box::new(step.clone())),
                    },
                    span,
                );
                let value = then(self, current)?;
                let stored = vec![name(&container, span), start, stop, step, value];
                out.push(Statement::Evaluate {
                    value: run(Intrinsic::SetSlice, stored, span),
                });
            }
            "subscript" => {
                let container = self.expression(t.required(target, "value")?)?;
                let container = self.hold("target", container, span, &mut out);
                let key = self.subscript_key(&t.fields(target, "subscript"), span)?;
                let key = self.hold("key", key, span, &mut out);
                let value = then(self, index(name(&container, span), name(&key, span), span))?;
                let place = Place {
                    root: container,
                    path: vec![Projection::Index(name(&key, span))],
                };
                out.push(Statement::Set { place, value, span });
            }
            kind => {
                return Err(self.error(
                    target,
                    &format!("cannot assign to a {kind} with {operator}"),
                ));
            }
        }
        Ok(out)
    }

    /// `value` once it has been evaluated, in `out`: Python evaluates an
    /// assignment's value before the parts of its target, and those may
    /// bind any name of the program's (`f().x = y`, where `f` sets `y`). A
    /// literal, and a variable of the lowering's own, are what they are
    /// whenever they are read; anything else is held in a variable.
    fn evaluated(&mut self, value: Expression, span: Span, out: &mut Vec<Statement>) -> Expression {
        match &value.kind {
            K::Literal(_) => value,
            K::Name(held) if held.starts_with('$') => value,
            _ => name(&self.hold("value", value, span, out), span),
        }
    }

    /// Binds `value` to a new variable in `out`, for a part of a target
    /// that is evaluated once and used more than once. The variable's name.
    fn hold(
        &mut self,
        base: &str,
        value: Expression,
        span: Span,
        out: &mut Vec<Statement>,
    ) -> String {
        let held = self.fresh(base);
        out.push(let_(&held, value, span));
        held
    }

    fn assignment(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        // `a = b = value` nests one assignment in the other's right side.
        let mut targets = vec![t.required(n, "left")?];
        let mut right = t.field(n, "right");
        while let Some(r) = right {
            if t.kind(r) != "assignment" {
                break;
            }
            targets.push(t.required(r, "left")?);
            right = t.field(r, "right");
        }
        let Some(right) = right else {
            // An annotation alone binds nothing.
            return Ok(vec![]);
        };
        let value = self.expression(right)?;
        if targets.len() == 1 {
            return self.assign_to(targets[0], value);
        }
        let held = self.fresh("value");
        let mut out = vec![let_(&held, value, span)];
        for target in targets {
            out.extend(self.assign_to(target, name(&held, span))?);
        }
        Ok(out)
    }

    /// Assigns `value` to the target `n`: a name, an attribute, an element or
    /// a pattern to unpack.
    pub fn assign_to(&mut self, n: NodeId, value: Expression) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        Ok(match t.kind(n) {
            "identifier" => vec![assign(t.text(n), value, span)],
            "as_pattern_target" | "parenthesized_expression" => {
                let inner = t.children(n)[0];
                self.assign_to(inner, value)?
            }
            "subscript" if self.sliced(n) => {
                let mut out = vec![];
                let value = self.evaluated(value, span, &mut out);
                let container = self.expression(t.required(n, "value")?)?;
                let [start, stop, step] = self.slice_bounds(t.fields(n, "subscript")[0])?;
                out.push(Statement::Evaluate {
                    value: run(
                        Intrinsic::SetSlice,
                        vec![container, start, stop, step, value],
                        span,
                    ),
                });
                out
            }
            "attribute" | "subscript" => {
                let mut target = vec![];
                let place = self.place(n, &mut target)?;
                let mut out = vec![];
                // A place evaluates what its parts are after the value, but
                // a part bound to a variable is evaluated where it is bound.
                let value = if target.is_empty() {
                    value
                } else {
                    self.evaluated(value, span, &mut out)
                };
                out.extend(target);
                out.push(Statement::Set { place, value, span });
                out
            }
            "pattern_list" | "tuple_pattern" | "list_pattern" | "tuple" | "list"
            | "expression_list" => {
                let elements = t.children(n);
                let held = self.fresh("unpack");
                let star = elements
                    .iter()
                    .position(|&c| t.kind(c) == "list_splat_pattern" || t.kind(c) == "list_splat");
                // As many values as targets, the starred one aside.
                let starred = e(K::Literal(Literal::Boolean(star.is_some())), span);
                let count = int(elements.len() - usize::from(star.is_some()), span);
                let taken = run(Intrinsic::Unpack, vec![value, count, starred], span);
                let mut out = vec![let_(&held, taken, span)];
                for (i, &element) in elements.iter().enumerate() {
                    let part = match star {
                        Some(s) if i == s => {
                            let after = elements.len() - s - 1;
                            let stop = if after == 0 {
                                None
                            } else {
                                Some(Box::new(e(
                                    K::Literal(Literal::Integer(format!("-{after}"))),
                                    span,
                                )))
                            };
                            let inner = t.children(element)[0];
                            let slice = e(
                                K::Slice {
                                    value: Box::new(name(&held, span)),
                                    start: Some(Box::new(int(s, span))),
                                    stop,
                                    step: None,
                                },
                                span,
                            );
                            out.extend(self.assign_to(inner, slice)?);
                            continue;
                        }
                        Some(s) if i > s => e(
                            K::Literal(Literal::Integer(format!("-{}", elements.len() - i))),
                            span,
                        ),
                        _ => int(i, span),
                    };
                    out.extend(self.assign_to(element, index(name(&held, span), part, span))?);
                }
                out
            }
            _ => return Err(self.error(n, &format!("cannot assign to a {}", t.kind(n)))),
        })
    }

    /// The place an attribute or subscript target writes, binding its parts
    /// to variables (in `out`) when they are not names.
    fn place(&mut self, n: NodeId, out: &mut Vec<Statement>) -> R<Place> {
        let t = self.t;
        let span = t.span(n);
        let mut path = vec![];
        let mut at = n;
        loop {
            match t.kind(at) {
                "attribute" => {
                    let attribute = self.mangled(t.text(t.required(at, "attribute")?));
                    path.push(Projection::Field(attribute));
                    at = t.required(at, "object")?;
                }
                "subscript" => {
                    let subscripts = t.fields(at, "subscript");
                    if subscripts.iter().any(|&s| t.kind(s) == "slice") {
                        return Err(self.error(at, "assigning to a slice"));
                    }
                    let key = self.subscript_key(&subscripts, span)?;
                    path.push(Projection::Index(key));
                    at = t.required(at, "value")?;
                }
                "identifier" => {
                    path.reverse();
                    return Ok(Place {
                        root: t.text(at).into(),
                        path,
                    });
                }
                _ => {
                    let held = self.fresh("target");
                    let value = self.expression(at)?;
                    out.push(let_(&held, value, span));
                    path.reverse();
                    return Ok(Place { root: held, path });
                }
            }
        }
    }

    pub fn subscript_key(&mut self, subscripts: &[NodeId], span: Span) -> R<Expression> {
        if subscripts.len() == 1 {
            return self.expression(subscripts[0]);
        }
        let mut elements = vec![];
        for &s in subscripts {
            elements.push(self.expression(s)?);
        }
        Ok(e(K::Tuple { elements }, span))
    }

    /// Whether a subscript is a single slice, `x[a:b]`.
    fn sliced(&self, n: NodeId) -> bool {
        let subscripts = self.t.fields(n, "subscript");
        subscripts.len() == 1 && self.t.kind(subscripts[0]) == "slice"
    }

    fn delete(&mut self, n: NodeId) -> R<Statement> {
        let t = self.t;
        let span = t.span(n);
        Ok(match t.kind(n) {
            "subscript" if self.sliced(n) => {
                let container = self.expression(t.required(n, "value")?)?;
                let [start, stop, step] = self.slice_bounds(t.fields(n, "subscript")[0])?;
                Statement::Evaluate {
                    value: run(
                        Intrinsic::DelSlice,
                        vec![container, start, stop, step],
                        span,
                    ),
                }
            }
            "subscript" => {
                let container = self.expression(t.required(n, "value")?)?;
                let subscripts = t.fields(n, "subscript");
                let key = self.subscript_key(&subscripts, span)?;
                Statement::Remove { container, key }
            }
            "attribute" => Statement::Evaluate {
                value: call(
                    "delattr",
                    vec![
                        self.expression(t.required(n, "object")?)?,
                        string(&self.mangled(t.text(t.required(n, "attribute")?)), span),
                    ],
                    span,
                ),
            },
            // A name the top level declares global is deleted from the
            // globals, which may be a scope around this one.
            "identifier"
                if self.info.in_place
                    && self.namespaces.is_empty()
                    && self.top_globals.iter().any(|g| g == t.text(n)) =>
            {
                Statement::Evaluate {
                    value: run(Intrinsic::UnbindGlobal, vec![string(t.text(n), span)], span),
                }
            }
            // In a class body, a name it declares global is the module's,
            // and one it declares nonlocal the enclosing function's.
            "identifier"
                if self
                    .namespaces
                    .last()
                    .is_some_and(|ns| ns.class_locals.is_some()) =>
            {
                let ns = self.namespaces.last().expect("a class body");
                let name = t.text(n);
                if let Some((_, held)) = ns.globals.iter().find(|(g, _)| g == name) {
                    Statement::Evaluate {
                        value: run(Intrinsic::UnbindGlobal, vec![string(held, span)], span),
                    }
                } else if let Some((_, held)) = ns.nonlocals.iter().find(|(g, _)| g == name) {
                    Statement::Evaluate {
                        value: run(Intrinsic::UnbindOutside, vec![string(held, span)], span),
                    }
                } else {
                    Statement::Unbind {
                        name: name.to_string(),
                    }
                }
            }
            "identifier" => Statement::Unbind {
                name: t.text(n).to_string(),
            },
            _ => return Err(self.error(n, &format!("cannot delete a {}", t.kind(n)))),
        })
    }

    fn if_statement(&mut self, n: NodeId) -> R<Statement> {
        let t = self.t;
        let condition = self.expression(t.required(n, "condition")?)?;
        let then_body = self.block(t.required(n, "consequence")?)?;
        let alternatives = t.fields(n, "alternative");
        let else_body = self.alternatives(&alternatives)?;
        Ok(Statement::If {
            condition,
            then_body,
            else_body,
        })
    }

    fn alternatives(&mut self, alternatives: &[NodeId]) -> R<Vec<Statement>> {
        let t = self.t;
        let Some((&first, rest)) = alternatives.split_first() else {
            return Ok(vec![]);
        };
        match t.kind(first) {
            "elif_clause" => {
                let condition = self.expression(t.required(first, "condition")?)?;
                let then_body = self.block(t.required(first, "consequence")?)?;
                let else_body = self.alternatives(rest)?;
                Ok(vec![Statement::If {
                    condition,
                    then_body,
                    else_body,
                }])
            }
            "else_clause" => self.block(t.required(first, "body")?),
            _ => Err(self.unsupported(first)),
        }
    }

    /// Lowers a loop's body, and the `else` clause that runs when no
    /// `break` left it.
    fn looped(
        &mut self,
        n: NodeId,
        body: impl FnOnce(&mut Self) -> R<Statement>,
    ) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let alternative = t.field(n, "alternative");
        let broke = alternative.map(|_| self.fresh("broke"));
        self.frame().loops.push(LoopFrame {
            broke: broke.clone(),
        });
        let looped = body(self);
        self.frame().loops.pop();
        let looped = looped?;
        let Some(broke) = broke else {
            return Ok(vec![looped]);
        };
        let else_body = self.block(t.required(alternative.unwrap_or(n), "body")?)?;
        Ok(vec![
            let_(&broke, e(K::Literal(Literal::Boolean(false)), span), span),
            looped,
            Statement::If {
                condition: name(&broke, span),
                then_body: vec![],
                else_body,
            },
        ])
    }

    fn while_statement(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        self.looped(n, |this| {
            let condition = this.expression(t.required(n, "condition")?)?;
            let body = this.block(t.required(n, "body")?)?;
            Ok(Statement::While {
                condition,
                body,
                label: None,
            })
        })
    }

    fn for_statement(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        if t.all_children(n).iter().any(|&c| t.kind(c) == "async") {
            return Err(self.error(n, "async for"));
        }
        self.looped(n, |this| {
            let iterable = this.expression(t.required(n, "right")?)?;
            let each = this.fresh("each");
            let mut body = this.assign_to(t.required(n, "left")?, name(&each, span))?;
            body.extend(this.block(t.required(n, "body")?)?);
            Ok(Statement::ForEach {
                name: each,
                iterable,
                body,
                label: None,
            })
        })
    }

    fn try_statement(&mut self, n: NodeId) -> R<Statement> {
        let t = self.t;
        let body = self.block(t.required(n, "body")?)?;
        let mut handlers = vec![];
        let mut else_body = vec![];
        let mut finally_body = vec![];
        for c in t.children(n) {
            match t.kind(c) {
                "except_clause" => handlers.push(self.handler(c)?),
                "except_group_clause" => return Err(self.error(c, "except*")),
                "else_clause" => else_body = self.block(t.required(c, "body")?)?,
                "finally_clause" => {
                    let block = t.children(c)[0];
                    finally_body = self.block(block)?;
                }
                _ => {}
            }
        }
        Ok(Statement::Try {
            body,
            handlers,
            else_body,
            finally_body,
        })
    }

    fn handler(&mut self, n: NodeId) -> R<Handler> {
        let t = self.t;
        let (matches, alias) = match t.field(n, "value") {
            None => (None, None),
            Some(v) if t.kind(v) == "as_pattern" => {
                let class = t.children(v)[0];
                let alias = t
                    .field(v, "alias")
                    .map(|a| t.text(t.children(a)[0]).to_string());
                (Some(self.expression(class)?), alias)
            }
            Some(v) => (Some(self.expression(v)?), None),
        };
        let block = t
            .children(n)
            .into_iter()
            .rfind(|&c| t.kind(c) == "block")
            .ok_or_else(|| self.error(n, "except without a body"))?;
        Ok(Handler {
            matches,
            name: alias,
            body: self.block(block)?,
        })
    }

    fn with_statement(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let items: Vec<NodeId> = t
            .children(n)
            .into_iter()
            .filter(|&c| t.kind(c) == "with_clause")
            .flat_map(|c| t.children(c))
            .collect();
        let mut body = self.block(t.required(n, "body")?)?;
        // The last item is innermost.
        for &item in items.iter().rev() {
            let value = t.required(item, "value")?;
            let (context, alias) = if t.kind(value) == "as_pattern" {
                (t.children(value)[0], t.field(value, "alias"))
            } else {
                (value, None)
            };
            let held = self.fresh("context");
            let mut setup = vec![let_(&held, self.expression(context)?, span)];
            // `$enter` enters it, or says it is no context manager.
            let entered = run(Intrinsic::Enter, vec![name(&held, span)], span);
            match alias {
                Some(alias) => setup.extend(self.assign_to(alias, entered)?),
                None => setup.push(Statement::Evaluate { value: entered }),
            }
            // As Python does: an exception from the body goes to `__exit__`,
            // and is raised again unless that returns true; otherwise
            // `__exit__` gets three `None`s once the body is left, however.
            let exit = |arguments: Vec<Expression>| {
                invoke(
                    field(name(&held, span), "__exit__", span),
                    arguments.into_iter().map(Argument::Positional).collect(),
                    span,
                )
            };
            let raised = self.fresh("raised");
            let caught = self.fresh("caught");
            let suppressed = exit(vec![
                call("type", vec![name(&caught, span)], span),
                name(&caught, span),
                none(span),
            ]);
            setup.push(let_(
                &raised,
                e(K::Literal(Literal::Boolean(false)), span),
                span,
            ));
            setup.push(Statement::Try {
                body,
                handlers: vec![Handler {
                    matches: None,
                    name: Some(caught.clone()),
                    body: vec![
                        assign(&raised, e(K::Literal(Literal::Boolean(true)), span), span),
                        Statement::If {
                            condition: e(
                                K::Unary {
                                    op: UnaryOp::Not,
                                    operand: Box::new(suppressed),
                                },
                                span,
                            ),
                            then_body: vec![Statement::Raise { value: None }],
                            else_body: vec![],
                        },
                    ],
                }],
                else_body: vec![],
                finally_body: vec![Statement::If {
                    condition: e(
                        K::Unary {
                            op: UnaryOp::Not,
                            operand: Box::new(name(&raised, span)),
                        },
                        span,
                    ),
                    then_body: vec![Statement::Evaluate {
                        value: exit(vec![none(span), none(span), none(span)]),
                    }],
                    else_body: vec![],
                }],
            });
            body = setup;
        }
        Ok(body)
    }

    fn import_statement(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let mut out = vec![];
        for item in t.fields(n, "name") {
            match t.kind(item) {
                "aliased_import" => {
                    let module = t.text(t.required(item, "name")?);
                    let alias = t.text(t.required(item, "alias")?);
                    let module = dotted(module);
                    out.push(assign(alias, module_value(&module, span), span));
                }
                _ => {
                    let module = dotted(t.text(item));
                    let top = module.split('.').next().unwrap_or("").to_string();
                    if top != module {
                        out.push(Statement::Evaluate {
                            value: run(Intrinsic::ImportDotted, vec![string(&module, span)], span),
                        });
                    }
                    out.push(assign(&top, import(&top, span), span));
                }
            }
        }
        Ok(out)
    }

    fn import_from_statement(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let module = t.required(n, "module_name")?;
        let module = self.module_name(module)?;
        if t.children(n)
            .iter()
            .any(|&c| t.kind(c) == "wildcard_import")
        {
            return Ok(vec![Statement::Spread {
                from: run(Intrinsic::Public, vec![module_value(&module, span)], span),
                exclude: vec![],
            }]);
        }
        let mut out = vec![];
        for item in t.fields(n, "name") {
            let (member, alias) = match t.kind(item) {
                "aliased_import" => (
                    dotted(t.text(t.required(item, "name")?)),
                    t.text(t.required(item, "alias")?).to_string(),
                ),
                _ => {
                    let member = dotted(t.text(item));
                    (member.clone(), member)
                }
            };
            out.push(assign(
                &alias,
                run(
                    Intrinsic::ImportFrom,
                    vec![
                        module_value(&module, span),
                        string(&module, span),
                        string(&member, span),
                    ],
                    span,
                ),
                span,
            ));
        }
        Ok(out)
    }

    /// A `from` import's module, with a relative one resolved against the
    /// file's package.
    fn module_name(&self, n: NodeId) -> R<String> {
        let t = self.t;
        if t.kind(n) != "relative_import" {
            return Ok(dotted(t.text(n)));
        }
        let text = t.text(n);
        let dots = text.chars().take_while(|&c| c == '.').count();
        let rest = dotted(&text[dots..]);
        let mut base: Vec<&str> = if self.info.package.is_empty() {
            vec![]
        } else {
            self.info.package.split('.').collect()
        };
        for _ in 1..dots {
            if base.pop().is_none() {
                return Err(self.error(n, "a relative import beyond the top package"));
            }
        }
        if !rest.is_empty() {
            base.push(&rest);
        }
        Ok(base.join("."))
    }

    /// The parameters of a `def` or `lambda`, with each default evaluated
    /// now (Python evaluates defaults once, where the function is defined)
    /// into a variable bound in `setup`.
    pub fn parameters(
        &mut self,
        n: Option<NodeId>,
        setup: &mut Vec<Statement>,
    ) -> R<Vec<Parameter>> {
        let t = self.t;
        let mut parameters = vec![];
        let Some(n) = n else {
            return Ok(parameters);
        };
        let mut keyword_only = false;
        for p in t.all_children(n) {
            let span = t.span(p);
            let (name_node, default, kind) = match t.kind(p) {
                "identifier" => (p, None, None),
                "typed_parameter" => {
                    let inner = t.children(p)[0];
                    match t.kind(inner) {
                        "list_splat_pattern" => {
                            (t.children(inner)[0], None, Some(ParameterKind::Rest))
                        }
                        "dictionary_splat_pattern" => {
                            (t.children(inner)[0], None, Some(ParameterKind::Keywords))
                        }
                        _ => (inner, None, None),
                    }
                }
                "default_parameter" | "typed_default_parameter" => {
                    (t.required(p, "name")?, Some(t.required(p, "value")?), None)
                }
                "list_splat_pattern" => (t.children(p)[0], None, Some(ParameterKind::Rest)),
                "dictionary_splat_pattern" => {
                    (t.children(p)[0], None, Some(ParameterKind::Keywords))
                }
                "keyword_separator" | "*" => {
                    keyword_only = true;
                    continue;
                }
                _ => continue,
            };
            let kind = match kind {
                Some(ParameterKind::Rest) => {
                    keyword_only = true;
                    ParameterKind::Rest
                }
                Some(kind) => kind,
                None if keyword_only => ParameterKind::KeywordOnly,
                None => ParameterKind::Positional,
            };
            let mut parameter = Parameter::new(t.text(name_node), ValueType::Dynamic, span);
            parameter.kind = kind;
            if let Some(default) = default {
                let held = self.fresh("default");
                let value = self.expression(default)?;
                setup.push(let_(&held, value, span));
                parameter.default = Some(name(&held, span));
            }
            parameters.push(parameter);
        }
        Ok(parameters)
    }

    /// Lowers a function body into a new function of the program, giving
    /// its name.
    pub fn function(
        &mut self,
        base: &str,
        parameters: Vec<Parameter>,
        body: &[NodeId],
        class: Option<String>,
        span: Span,
    ) -> R<String> {
        let t = self.t;
        let locals = Locals::of(t, body);
        let parameter_names: Vec<&str> = parameters.iter().map(|p| p.name.as_str()).collect();
        let mut statements: Vec<Statement> = locals
            .assigned
            .iter()
            .filter(|n| !parameter_names.contains(&n.as_str()))
            .flat_map(|n| declare(n, span))
            .collect();
        self.frames.push(FunctionFrame {
            generator: locals.yields,
            first_parameter: parameters.first().map(|p| p.name.clone()),
            class,
            loops: vec![],
        });
        let mut names: Vec<String> = parameters.iter().map(|p| p.name.clone()).collect();
        names.extend(
            locals
                .assigned
                .iter()
                .filter(|n| !parameter_names.contains(&n.as_str()) && !locals.outer.contains(*n))
                .cloned(),
        );
        self.namespaces.push(NamespaceNames {
            names,
            ..NamespaceNames::default()
        });
        let mut lowered = self.inside(base, |this| this.statements(body));
        self.namespaces.pop();
        self.frames.pop();
        // The docstring goes first, where it is found.
        if let Ok(lowered) = &mut lowered
            && matches!(
                lowered.first(),
                Some(Statement::Evaluate { value })
                    if matches!(value.kind, K::Literal(Literal::String(_)))
            )
        {
            statements.insert(0, lowered.remove(0));
        }
        let qualified = self.fresh(&format!("{}#", self.qualified(base)));
        if locals.yields {
            // A generator's call binds its parameters and gives a generator
            // that runs the body, closed over that call, when first asked.
            let body = format!("{qualified}$body");
            self.functions.push(Function {
                name: body.clone(),
                parameters: vec![],
                return_type: ValueType::Dynamic,
                body: lowered?,
                span,
            });
            statements.push(Statement::Return {
                value: run(
                    Intrinsic::Generator,
                    vec![
                        e(K::Function { name: body }, span),
                        crate::ir::string(&self.qualified(base), span),
                    ],
                    span,
                ),
            });
        } else {
            statements.extend(lowered?);
        }
        self.functions.push(Function {
            name: qualified.clone(),
            parameters,
            return_type: ValueType::Dynamic,
            body: statements,
            span,
        });
        Ok(qualified)
    }

    /// The function `function`, whose parameters' defaults `setup` binds.
    /// Python evaluates defaults once, where the function is defined, and
    /// each function made keeps its own: they are passed to a maker whose
    /// call holds them, and the function closes over that call.
    pub(crate) fn with_defaults(
        &mut self,
        function: String,
        setup: Vec<Statement>,
        span: Span,
    ) -> Expression {
        let made = e(K::Function { name: function }, span);
        if setup.is_empty() {
            return made;
        }
        let mut parameters = vec![];
        let mut arguments = vec![];
        for statement in setup {
            if let Statement::Let {
                name: held, value, ..
            } = statement
            {
                parameters.push(Parameter::new(&held, ValueType::Dynamic, span));
                arguments.push(Argument::Positional(value));
            }
        }
        let maker = self.function_of(
            "defaults",
            parameters,
            vec![Statement::Return { value: made }],
            span,
        );
        invoke(e(K::Function { name: maker }, span), arguments, span)
    }

    fn function_definition(&mut self, n: NodeId, decorators: Vec<Expression>) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let coroutine = t.all_children(n).iter().any(|&c| t.kind(c) == "async");
        let def_name = t.text(t.required(n, "name")?).to_string();
        let mut setup = vec![];
        let parameters = self.parameters(t.field(n, "parameters"), &mut setup)?;
        let body = t.children(t.required(n, "body")?);
        let class = self.frame().class.clone();
        let function = if coroutine {
            // Coroutines are not run: defining one is fine, and calling it
            // says so rather than running it as if it were not one.
            let message = format!("{def_name} is a coroutine, which is not supported");
            let raise = Statement::Raise {
                value: Some(call(
                    ExceptionClass::NotImplementedError.name(),
                    vec![string(&message, span)],
                    span,
                )),
            };
            self.function_of(&def_name, parameters, vec![raise], span)
        } else {
            self.function(&def_name, parameters, &body, class, span)?
        };
        let mut value = self.with_defaults(function, setup, span);
        for decorator in decorators.into_iter().rev() {
            value = invoke(decorator, vec![Argument::Positional(value)], span);
        }
        Ok(vec![assign(&def_name, value, span)])
    }

    fn class_definition(&mut self, n: NodeId, decorators: Vec<Expression>) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let class_name = t.text(t.required(n, "name")?).to_string();
        let mut bases = vec![];
        let mut metaclass = None;
        // The definition's other keywords, for the bases' __init_subclass__.
        let mut keywords = vec![];
        if let Some(arguments) = t.field(n, "superclasses") {
            for a in t.children(arguments) {
                if t.kind(a) != "keyword_argument" {
                    bases.push(Argument::Positional(self.expression(a)?));
                } else if let (Some(key), Some(value)) = (t.field(a, "name"), t.field(a, "value"))
                    && t.text(key) == "metaclass"
                {
                    metaclass = Some(self.expression(value)?);
                } else if let (Some(key), Some(value)) = (t.field(a, "name"), t.field(a, "value")) {
                    keywords.push(Argument::Keyword(
                        t.text(key).to_string(),
                        self.expression(value)?,
                    ));
                }
            }
        }
        // Python's own types are bases through what stands for them as
        // classes, and what is not a class through `__mro_entries__`: one
        // tuple of the classes they all stand for.
        let bases = if bases.is_empty() {
            vec![]
        } else {
            vec![invoke(intrinsic(Intrinsic::Bases, span), bases, span)]
        };
        let body_nodes = t.children(t.required(n, "body")?);
        // The class body runs in a namespace whose bindings are its members;
        // a method defined in it knows its class for `super()`.
        let assigned = Locals::of(t, &body_nodes).assigned;
        // What the body itself declares global or nonlocal (not its methods).
        let (mut class_globals, mut class_nonlocals) = (vec![], vec![]);
        let mut pending = body_nodes.clone();
        while let Some(at) = pending.pop() {
            match t.kind(at) {
                kind @ ("global_statement" | "nonlocal_statement") => {
                    for name in t.children(at) {
                        let name = t.text(name).to_string();
                        let held = match class_name.trim_start_matches('_') {
                            bare if name.starts_with("__")
                                && !name.ends_with("__")
                                && !bare.is_empty() =>
                            {
                                format!("_{bare}{name}")
                            }
                            _ => name.clone(),
                        };
                        if kind == "nonlocal_statement" {
                            class_nonlocals.push((name, held));
                        } else {
                            class_globals.push((name, held));
                        }
                    }
                }
                "function_definition" | "class_definition" | "decorated_definition" | "lambda" => {}
                _ => pending.extend(t.children(at)),
            }
        }
        // Private names (`__x`) the class's own are renamed once it is made.
        let private = assigned
            .iter()
            .any(|n| n.starts_with("__") && !n.ends_with("__"));
        // A class defining `__eq__` is made there too, which gives it the
        // `__hash__` of None CPython's `type.__new__` gives one defining no
        // `__hash__`, once a metaclass has had the namespace as the body
        // left it.
        let equality = assigned.iter().any(|n| n == "__eq__");
        let made =
            !bases.is_empty() || metaclass.is_some() || private || !keywords.is_empty() || equality;
        let mut members = assigned
            .iter()
            .flat_map(|n| declare(n, span))
            .collect::<Vec<_>>();
        let class_locals = self.fresh("class_locals");
        // The variables made from here on hold parts of the body's
        // statements.
        let before = self.counter;
        // As in Python, a class's docstring is its `__doc__`. A class whose
        // body does not start with one has `__doc__` None, set once the body
        // has run (unless the body set it), so that while it runs the name
        // is read from outside as Python reads it; each class has its own,
        // so it is not read from a base.
        let doc = self.docstring(&body_nodes)?.map(|doc| string(&doc, span));
        let doc_assigned = assigned.iter().any(|n| n == "__doc__");
        let mut names = vec!["__module__".to_string()];
        if doc.is_some() && !doc_assigned {
            names.push("__doc__".to_string());
        }
        names.extend(assigned);
        self.namespaces.push(NamespaceNames {
            names,
            class_locals: Some(class_locals.clone()),
            used: false,
            globals: class_globals,
            nonlocals: class_nonlocals,
        });
        // As in Python, a class knows the module it was defined in.
        members.push(let_("__module__", string(&self.info.name, span), span));
        let doc_set = doc.is_some();
        if let Some(doc) = doc {
            members.push(let_("__doc__", doc, span));
        }
        // Annotated names, with their annotations as written (unevaluated,
        // as under `from __future__ import annotations`).
        let mut annotations = vec![];
        for &statement in &body_nodes {
            if t.kind(statement) != "expression_statement" {
                continue;
            }
            for c in t.children(statement) {
                if t.kind(c) == "assignment"
                    && let (Some(left), Some(kind)) = (t.field(c, "left"), t.field(c, "type"))
                    && t.kind(left) == "identifier"
                {
                    // A private name is annotated as the member it becomes.
                    let annotated = t.text(left);
                    let owner = class_name.trim_start_matches('_');
                    let annotated = if annotated.starts_with("__")
                        && !annotated.ends_with("__")
                        && !owner.is_empty()
                    {
                        format!("_{owner}{annotated}")
                    } else {
                        annotated.to_string()
                    };
                    annotations.push((string(&annotated, span), string(t.text(kind), span)));
                }
            }
        }
        if !annotations.is_empty() {
            members.push(let_(
                "__annotations__",
                e(
                    K::Map {
                        entries: annotations,
                    },
                    span,
                ),
                span,
            ));
        }
        let saved = self.frame().class.replace(class_name.clone());
        self.within.push(class_name.clone());
        let lowered = self.statements(&body_nodes);
        self.within.pop();
        self.frame().class = saved;
        let used = self.namespaces.pop().is_some_and(|n| n.used);
        // What the body's `locals()` gave, which it may have changed.
        if used {
            members.push(let_(
                &class_locals,
                list(
                    vec![
                        e(K::Map { entries: vec![] }, span),
                        e(K::Map { entries: vec![] }, span),
                    ],
                    span,
                ),
                span,
            ));
        }
        members.extend(lowered?);
        if !doc_set && !doc_assigned {
            members.push(let_("__doc__", none(span), span));
        }
        let mut value = e(
            K::Class {
                name: class_name.clone(),
                bases,
                members: Box::new(e(K::Namespace { body: members }, span)),
                constructor: "__init__".into(),
            },
            span,
        );
        if used {
            value = run(
                Intrinsic::ClassLocals,
                vec![value, string(&class_locals, span)],
                span,
            );
        } else if self.counter != before {
            // The variables the body's statements were lowered with are
            // not the class's members.
            value = run(Intrinsic::ClassOwn, vec![value], span);
        }
        // A metaclass, given or inherited, makes the class from what the
        // body defined.
        if made {
            let mut arguments = vec![Argument::Positional(value)];
            arguments.extend(metaclass.map(Argument::Positional));
            arguments.extend(keywords);
            value = invoke(intrinsic(Intrinsic::MadeClass, span), arguments, span);
        }
        for decorator in decorators.into_iter().rev() {
            value = invoke(decorator, vec![Argument::Positional(value)], span);
        }
        Ok(vec![assign(&class_name, value, span)])
    }
}

/// A dotted name without the spaces Python allows around its dots.
fn dotted(text: &str) -> String {
    text.split('.').map(str::trim).collect::<Vec<_>>().join(".")
}

fn import(module: &str, span: Span) -> Expression {
    e(
        K::Import {
            module: module.into(),
        },
        span,
    )
}

/// The semantic operator of a Python binary operator.
pub(crate) fn binary_op(operator: &str) -> Option<BinaryOp> {
    use BinaryOp as B;
    Some(match operator {
        "+" => B::Add,
        "-" => B::Subtract,
        "*" => B::Multiply,
        "/" => B::Divide,
        "//" => B::FloorDivide,
        "%" => B::Modulo,
        "**" => B::Power,
        "<<" => B::ShiftLeft,
        ">>" => B::ShiftRight,
        "&" => B::BitAnd,
        "|" => B::BitOr,
        "^" => B::BitXor,
        "==" => B::Equal,
        "!=" | "<>" => B::NotEqual,
        "<" => B::Less,
        "<=" => B::LessEqual,
        ">" => B::Greater,
        ">=" => B::GreaterEqual,
        "in" => B::In,
        "not in" => B::NotIn,
        "is" => B::Is,
        "is not" => B::IsNot,
        _ => return None,
    })
}
