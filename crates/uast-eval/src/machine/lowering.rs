use super::operation::Operation as O;
use super::owner_parts::OwnerParts;
use super::owner_walk::Walk;
use super::piece::Piece;
use super::scalar::{
    Scalar, arithmetic_mode_name, checked_binary_op_name, checked_unary_op_name, encode_value_type,
};
use super::variable::Variable;
use std::collections::{HashMap, HashSet};
use uast_core::{ByteOrder, Span};
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Function, Literal, Place, Program,
    Projection, Signedness, Statement, TypeDefinition, UnaryOp, ValueType,
};

/// An expression lowered: the expression, its type when known, and whether
/// a record or array it gives is a new block nothing else holds (so binding
/// it need not copy it).
type Lowered = (Expression, Option<ValueType>, bool);

/// The fields of a record by their names, the first of each name: where
/// each starts in a value of the record, and its type.
type Named = std::rc::Rc<HashMap<String, (u64, ValueType)>>;

/// Rewrites a program's machine constructs into what the evaluator runs:
/// see [`lower`](super::lower).
pub(crate) struct Lowering<'p> {
    /// The program's types, for layouts and fields, and which records
    /// implement its interfaces ([`Lowering::shape`]).
    shape: &'p Program,
    /// Where each implementation is among the program's, by its
    /// interface and its record.
    implemented: HashMap<(uast_semantic::TypeId, uast_semantic::TypeId), usize>,
    /// What each function the program defines or declares returns.
    returns: HashMap<String, ValueType>,
    /// The C library functions the program declares and does not define,
    /// by the operation a call of each runs.
    libc: HashMap<String, O>,
    /// The variables in scope, innermost scope last.
    scopes: Vec<HashMap<String, Variable>>,
    /// The owners bound in each scope, by its place in
    /// [`scopes`](Self::scopes), whose frame's depth a binding beside them
    /// keeps ([`home`]): what is written to one moves to that frame.
    homed: HashSet<(usize, String)>,
    /// The scalar variables of the function being lowered whose address it
    /// takes, which live in memory.
    cells: HashSet<String>,
    /// The type the function being lowered returns.
    returning: Option<ValueType>,
    /// The binding holding the depth of the frame of the function being
    /// lowered, whose blocks end when it returns.
    frame: Option<String>,
    /// The binding a function whose body has a `try` returns its value
    /// through: its frame ends in a `finally` around the whole body, after
    /// every `finally` of its own has run.
    guarded: Option<String>,
    /// Whether any function or top-level body in the program uses exceptions
    /// (`Try`, `TypedTry`, `Raise`, `TypedRaise`), so every lowered function
    /// must guard its frame in a `finally` to avoid leaking frames on unwind.
    has_exceptions: bool,
    /// How many bindings the lowering has made up, for their names.
    made: usize,
    /// The functions the program defines, by name, with each one's place
    /// in the table a function's address indexes.
    addresses: HashMap<String, u64>,
    /// Whether the program takes a function's address, so that the table
    /// is made.
    addressed: bool,
    /// The program's constant text, each made once before anything runs
    /// and there until the program ends.
    texts: Vec<Vec<u8>>,
    /// Which of the program's types hold an owner, read once.
    owning: uast_semantic::Owners,
    /// Where in a value of each type asked for its owners lie, found
    /// once for each type asked for.
    owners_of: std::cell::RefCell<HashMap<ValueType, std::rc::Rc<[u64]>>>,
    /// The parts that hold owners of each record or array walked
    /// through for its owners, one step down, found once for each.
    owner_parts: std::cell::RefCell<HashMap<uast_semantic::TypeId, std::rc::Rc<OwnerParts>>>,
    /// Whether a value of each record or array walked through holds an
    /// owner at all, found once for each: a record or an array whose
    /// owners all lie in zero-length arrays of them holds none, and is
    /// passed over where its type occurs instead of being walked down
    /// again at each place.
    contributes: std::cell::RefCell<HashMap<uast_semantic::TypeId, bool>>,
    /// The offset and type of each field of each record a field of
    /// which is asked for, by its name, the first of a name: found in one
    /// walk of the record's fields.
    fields_of: std::cell::RefCell<HashMap<uast_semantic::TypeId, Named>>,
    /// The layout of each record and array of the program asked for, or
    /// reached from one asked for, found once for the lowering: a record
    /// nested in many others is laid out once, not again for each layout
    /// or field offset that reaches it.
    layouts: std::cell::RefCell<uast_semantic::ProgramLayouts<'p>>,
}

/// Where the addresses of the program's functions start: far above any
/// block of memory, so that none is ever one.
pub(crate) const FUNCTIONS: u64 = 1 << 62;

/// What the table of the program's functions, in their order, is bound
/// to: a call through a function's address calls the one at its place.
const TABLE: &str = "$functions";

/// What a global's storage is bound to when the program runs, apart from
/// any variable the top level declares.
const GLOBAL: &str = "$global.";
/// What the binding of each constant text starts with.
const TEXT: &str = "$text.";

impl<'p> Lowering<'p> {
    /// What of `program` the lowering reads its layouts and fields from:
    /// its types and implementations. A lowering borrows it for as long
    /// as it is kept, with the layouts it finds of it.
    pub(crate) fn shape(program: &Program) -> Program {
        Program {
            types: program.types.clone(),
            implementations: program.implementations.clone(),
            ..Program::default()
        }
    }

    /// A lowering of `program`, whose types and implementations are
    /// `shape` ([`Lowering::shape`]).
    pub(crate) fn new(program: &Program, shape: &'p Program) -> Self {
        let mut returns = HashMap::new();
        for f in &program.functions {
            returns.insert(f.name.clone(), f.return_type);
        }
        let mut libc = HashMap::new();
        for d in &program.declarations {
            returns.insert(d.name.clone(), d.return_type);
            if let Some(operation) = O::of_libc(&d.name)
                && !program.functions.iter().any(|f| f.name == d.name)
            {
                libc.insert(d.name.clone(), operation);
            }
        }
        let has_exceptions =
            has_try(&program.body) || program.functions.iter().any(|f| has_try(&f.body));
        Self {
            owning: uast_semantic::Owners::new(shape),
            owners_of: std::cell::RefCell::new(HashMap::new()),
            owner_parts: std::cell::RefCell::new(HashMap::new()),
            contributes: std::cell::RefCell::new(HashMap::new()),
            fields_of: std::cell::RefCell::new(HashMap::new()),
            layouts: std::cell::RefCell::new(uast_semantic::ProgramLayouts::new(shape)),
            shape,
            implemented: program.implementation_index(),
            returns,
            libc,
            scopes: vec![HashMap::new()],
            homed: HashSet::new(),
            cells: HashSet::new(),
            returning: None,
            frame: None,
            guarded: None,
            has_exceptions,
            made: 0,
            addresses: program
                .functions
                .iter()
                .enumerate()
                .map(|(i, f)| (f.name.clone(), i as u64))
                .collect(),
            addressed: false,
            texts: vec![],
        }
    }

    /// The program with its globals in memory, set before its top level
    /// runs, and every machine construct rewritten.
    pub(crate) fn program(mut self, mut program: Program) -> Program {
        let mut body = vec![];
        let globals = std::mem::take(&mut program.globals);
        // Every global has its block before any is set, as one's value may
        // be the address of another.
        for g in &globals {
            let (size, align) = self.layout(g.value_type);
            body.push(Statement::Let {
                name: format!("{GLOBAL}{}", g.name),
                value_type: Some(ValueType::Pointer),
                value: call(O::Alloc, vec![int(size), int(align)], g.span),
                span: g.span,
            });
            // A reference is a scalar its block holds, as a number is.
            let variable = match self.scalar(g.value_type) {
                Some(_) => Variable::Cell(g.value_type),
                None => Variable::Value(g.value_type),
            };
            self.bind(&g.name, variable);
        }
        for g in &globals {
            let (value, _, _) = self.expression(&g.value);
            let place = name(&format!("{GLOBAL}{}", g.name), g.span);
            body.push(self.write(place, g.value_type, value, None, g.span));
        }
        self.cells = cells_of(&program.body);
        // The top level's own variables are apart from the globals, which
        // alone the functions see.
        self.scopes.push(HashMap::new());
        for statement in std::mem::take(&mut program.body) {
            body.extend(self.statement(statement));
        }
        self.scopes.pop();
        program.body = body;
        program.functions = std::mem::take(&mut program.functions)
            .into_iter()
            .map(|f| self.function(f))
            .collect();
        // Each text: its bytes and then a zero.
        let byte = Piece::Scalar(Scalar::Integer {
            bits: 8,
            signed: false,
        });
        for (at, bytes) in std::mem::take(&mut self.texts).iter().enumerate() {
            let mut arguments = vec![int(bytes.len() as u64 + 1), int(1)];
            for (offset, value) in bytes.iter().enumerate() {
                arguments.extend([int(offset as u64), piece(byte), int(u64::from(*value))]);
            }
            program.body.insert(
                at,
                Statement::Let {
                    name: format!("{TEXT}{at}"),
                    value_type: Some(ValueType::Pointer),
                    value: call(O::Build, arguments, Span::EMPTY),
                    span: Span::EMPTY,
                },
            );
        }
        // The table a function's address indexes, made before anything
        // runs.
        if self.addressed {
            let elements = program
                .functions
                .iter()
                .map(|f| {
                    Expression::new(
                        K::Function {
                            name: f.name.clone(),
                        },
                        Span::EMPTY,
                    )
                })
                .collect();
            program.body.insert(
                0,
                Statement::Let {
                    name: TABLE.to_string(),
                    value_type: None,
                    value: Expression::new(K::Tuple { elements }, Span::EMPTY),
                    span: Span::EMPTY,
                },
            );
        }
        program
    }

    fn function(&mut self, mut f: Function) -> Function {
        let saved = (
            std::mem::replace(&mut self.cells, cells_of(&f.body)),
            self.returning.replace(f.return_type),
            std::mem::take(&mut self.homed),
        );
        // The globals only: a function sees the module's top level, not
        // the scopes of the code that calls it.
        let globals = self.scopes[0].clone();
        let outer = std::mem::replace(&mut self.scopes, vec![globals, HashMap::new()]);
        // A default is evaluated where the function is, before its frame
        // opens.
        for p in &mut f.parameters {
            p.default = p.default.take().map(|d| self.expression(&d).0);
        }
        let frame = self.made("frame");
        let outer_frame = self.frame.replace(frame.clone());
        let guarded = (self.has_exceptions || has_try(&f.body)).then(|| self.made("result"));
        let outer_guarded = std::mem::replace(&mut self.guarded, guarded.clone());
        let mut body = vec![];
        for p in &f.parameters {
            let ty = p.value_type;
            let value = name(&p.name, p.span);
            if self.cells.contains(&p.name)
                && let Some(kind) = Scalar::of(ty)
            {
                body.push(Statement::Assign {
                    name: p.name.clone(),
                    value: call(O::Cell, vec![scalar(kind), value], p.span),
                    span: p.span,
                });
                self.bind(&p.name, Variable::Cell(ty));
            } else if self.is_memory_aggregate(ty) {
                // A record or array passed is the caller's copy.
                body.push(Statement::Assign {
                    name: p.name.clone(),
                    value: self.owned(value, ty, false, p.span),
                    span: p.span,
                });
                self.bind(&p.name, Variable::Value(ty));
            } else {
                // The block of an owner passed in is this function's to
                // end now.
                self.bind(&p.name, Variable::Value(ty));
                if self.owns(ty) {
                    body.push(Statement::Evaluate {
                        value: call(O::Adopt, vec![value], p.span),
                    });
                    body.push(self.homing(&p.name, p.span));
                }
            }
        }
        for statement in std::mem::take(&mut f.body) {
            body.extend(self.statement(statement));
        }
        let mut opened = vec![Statement::Let {
            name: frame.clone(),
            value_type: Some(ValueType::Integer),
            value: call(O::Enter, vec![], f.span),
            span: f.span,
        }];
        match guarded {
            Some(result) => {
                // The record or array returned outlives the frame.
                let kept = (self.is_memory_aggregate(f.return_type) || self.owns(f.return_type))
                    .then(|| name(&result, f.span));
                opened.push(Statement::Let {
                    name: result.clone(),
                    value_type: None,
                    value: int(0),
                    span: f.span,
                });
                opened.push(Statement::Try {
                    body,
                    handlers: vec![],
                    else_body: vec![],
                    finally_body: vec![leave(&frame, kept, f.span)],
                });
            }
            None => {
                opened.extend(body);
                opened.push(leave(&frame, None, f.span));
            }
        }
        f.body = opened;
        self.guarded = outer_guarded;
        self.frame = outer_frame;
        self.scopes = outer;
        (self.cells, self.returning, self.homed) = saved;
        f
    }

    /// A new name for a binding the lowering makes.
    fn made(&mut self, what: &str) -> String {
        self.made += 1;
        format!("${what}.{}", self.made)
    }

    /// The name `n` is bound to when the program runs: a global's storage
    /// apart from the variables of the top level.
    fn runtime(&self, n: &str) -> String {
        match self.scopes.iter().rposition(|s| s.contains_key(n)) {
            Some(0) => format!("{GLOBAL}{n}"),
            _ => n.to_string(),
        }
    }

    fn bind(&mut self, name: &str, variable: Variable) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), variable);
        }
    }

    /// The binding of the depth of the frame the owner `n`, bound in the
    /// innermost scope, lives in, made beside it.
    fn homing(&mut self, n: &str, span: Span) -> Statement {
        self.homed.insert((self.scopes.len() - 1, n.to_string()));
        Statement::Let {
            name: home(n),
            value_type: Some(ValueType::Integer),
            value: call(O::Depth, vec![], span),
            span,
        }
    }

    /// `value` written to the owner `n`, moved to the frame `n` lives in
    /// when a deeper one made it (in a loop's iteration, or a run grown
    /// there): it lives as long as `n` does.
    fn settled(&self, n: &str, value: Expression, span: Span) -> Expression {
        let homed = self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(n))
            .is_some_and(|at| self.homed.contains(&(at, n.to_string())));
        if homed {
            call(O::Settle, vec![value, name(&home(n), span)], span)
        } else {
            value
        }
    }

    fn variable(&self, name: &str) -> Option<Variable> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    fn nested(&mut self, body: Vec<Statement>) -> Vec<Statement> {
        self.scopes.push(HashMap::new());
        let out = body.into_iter().flat_map(|s| self.statement(s)).collect();
        self.scopes.pop();
        out
    }

    /// The size and alignment of a value of `ty`, laid out once for the
    /// lowering ([`Program::layout`]): a size of 0 and an alignment of 1
    /// where memory holds none.
    fn layout(&self, ty: ValueType) -> (u64, u64) {
        self.layouts
            .borrow_mut()
            .layout(ty)
            .map_or((0, 1), |layout| (layout.size, layout.align.max(1)))
    }

    /// The offset of each field of the record `id`, in order, and its
    /// type ([`Program::field_offsets`]), from the layouts kept for the
    /// lowering.
    fn field_offsets(&self, id: uast_semantic::TypeId) -> Option<Vec<(u64, ValueType)>> {
        self.layouts.borrow_mut().field_offsets(id)
    }

    fn statement(&mut self, statement: Statement) -> Vec<Statement> {
        use Statement as S;
        vec![match statement {
            S::Let {
                name: n,
                value_type,
                value,
                span,
            } => {
                let (value, inferred, fresh) = self.expression(&value);
                let ty = value_type.or(inferred);
                match ty {
                    Some(ty)
                        if self.cells.contains(&n)
                            && let Some(kind) = Scalar::of(ty) =>
                    {
                        self.bind(&n, Variable::Cell(ty));
                        S::Let {
                            name: n,
                            value_type: Some(ValueType::Pointer),
                            value: call(O::Cell, vec![scalar(kind), value], span),
                            span,
                        }
                    }
                    Some(ty) if self.is_memory_aggregate(ty) => {
                        self.bind(&n, Variable::Value(ty));
                        S::Let {
                            name: n,
                            value_type: Some(ty),
                            value: self.owned(value, ty, fresh, span),
                            span,
                        }
                    }
                    _ => {
                        if let Some(ty) = ty {
                            self.bind(&n, Variable::Value(ty));
                            if self.owns(ty) {
                                return vec![
                                    self.homing(&n, span),
                                    S::Let {
                                        name: n,
                                        value_type,
                                        value,
                                        span,
                                    },
                                ];
                            }
                        }
                        S::Let {
                            name: n,
                            value_type,
                            value,
                            span,
                        }
                    }
                }
            }
            S::Assign {
                name: n,
                value,
                span,
            } => {
                let (value, _, _) = self.expression(&value);
                match self.variable(&n) {
                    Some(Variable::Cell(ty)) => {
                        self.write(name(&self.runtime(&n), span), ty, value, None, span)
                    }
                    Some(Variable::Value(ty)) if self.is_memory_aggregate(ty) => {
                        self.write(name(&self.runtime(&n), span), ty, value, None, span)
                    }
                    Some(Variable::Value(ty)) if self.owns(ty) => S::Assign {
                        value: self.settled(&n, value, span),
                        name: n,
                        span,
                    },
                    _ => S::Assign {
                        name: n,
                        value,
                        span,
                    },
                }
            }
            S::Set { place, value, span } => {
                let (value, _, _) = self.expression(&value);
                match self.place(&place, span) {
                    Some((address, ty)) => self.write(address, ty, value, None, span),
                    None => S::Set {
                        place: self.dynamic_place(place),
                        value,
                        span,
                    },
                }
            }
            S::Store {
                address,
                value,
                order,
            } => {
                let span = address.span;
                let (address, _, _) = self.expression(&address);
                let (value, ty, _) = self.expression(&value);
                match ty {
                    Some(ty) => self.write(address, ty, value, order, span),
                    None => S::Evaluate {
                        value: call(
                            O::Unsupported,
                            vec![string("a store of a value whose type is not known")],
                            span,
                        ),
                    },
                }
            }
            S::Return { value } => {
                let span = value.span;
                let (value, ty, fresh) = self.expression(&value);
                let (value, kept) = match self.returning.or(ty) {
                    Some(ty) if self.is_memory_aggregate(ty) => {
                        (self.owned(value, ty, fresh, span), true)
                    }
                    // The owner returned holds its block on, in the
                    // caller's frame.
                    Some(ty) if self.owns(ty) => (value, true),
                    _ => (value, false),
                };
                if let Some(result) = self.guarded.clone() {
                    return vec![
                        S::Assign {
                            name: result.clone(),
                            value,
                            span,
                        },
                        S::Return {
                            value: name(&result, span),
                        },
                    ];
                }
                let Some(frame) = self.frame.clone() else {
                    return vec![S::Return { value }];
                };
                // The value is computed before the frame's blocks end, and
                // a record or array returned outlives them.
                let result = self.made("result");
                return vec![
                    S::Let {
                        name: result.clone(),
                        value_type: None,
                        value,
                        span,
                    },
                    leave(&frame, kept.then(|| name(&result, span)), span),
                    S::Return {
                        value: name(&result, span),
                    },
                ];
            }
            S::If {
                condition,
                then_body,
                else_body,
            } => S::If {
                condition: self.expression(&condition).0,
                then_body: self.nested(then_body),
                else_body: self.nested(else_body),
            },
            S::While {
                condition,
                body,
                label,
            } => {
                let condition = self.expression(&condition).0;
                let span = condition.span;
                let (depth, set, body) = self.iterated(body, span);
                // The last iteration's blocks end once the loop is over.
                return vec![
                    set,
                    S::While {
                        condition,
                        body,
                        label,
                    },
                    leave(&depth, None, span),
                ];
            }
            S::ForEach {
                name: n,
                iterable,
                body,
                label,
            } => {
                let iterable = self.expression(&iterable).0;
                let span = iterable.span;
                let (depth, set, body) = self.iterated(body, span);
                return vec![
                    set,
                    S::ForEach {
                        name: n,
                        iterable,
                        body,
                        label,
                    },
                    leave(&depth, None, span),
                ];
            }
            S::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => S::Try {
                body: self.nested(body),
                handlers: handlers
                    .into_iter()
                    .map(|mut h| {
                        h.body = self.nested(std::mem::take(&mut h.body));
                        h
                    })
                    .collect(),
                else_body: self.nested(else_body),
                finally_body: self.nested(finally_body),
            },
            S::Print { values } => S::Print {
                values: values.iter().map(|v| self.expression(v).0).collect(),
            },
            S::Assert { condition } => S::Assert {
                condition: self.expression(&condition).0,
            },
            // The run moves to a block of the new count, which the owner
            // then holds as it held the old one.
            S::Evaluate { value } if matches!(value.kind, K::Resize { .. }) => {
                let span = value.span;
                let K::Resize {
                    place,
                    count,
                    value: each,
                } = &value.kind
                else {
                    return vec![];
                };
                let element = match self.variable(&place.root) {
                    Some(Variable::Value(ty)) if place.path.is_empty() => {
                        match self.access_target(ty) {
                            Some(ValueType::Aggregate(id)) => match self.shape.definition(id) {
                                Some(TypeDefinition::Run { element, .. }) => Some(*element),
                                _ => None,
                            },
                            _ => None,
                        }
                    }
                    _ => None,
                };
                // An owner held in memory (a field of a record): the
                // block moves, and the slot holds where it went.
                if element.is_none()
                    && !place.path.is_empty()
                    && let Some(owner) = self.reached(&place.root, &place.path)
                    && self.owns(owner)
                    && let Some(ValueType::Aggregate(id)) = self.access_target(owner)
                    && let Some(TypeDefinition::Run { element, .. }) = self.shape.definition(id)
                    && let Some((slot, _)) = self.place(place, span)
                {
                    let element = *element;
                    let at = self.made("slot");
                    let (count, _, _) = self.expression(count);
                    let (each, _, _) = self.expression(each);
                    let (size, align) = self.layout(element);
                    let kind = self.piece(element);
                    let held = call(
                        O::Load,
                        vec![scalar(Scalar::Pointer), name(&at, span)],
                        span,
                    );
                    // The first block of an empty run is held by the
                    // slot's block once written there, not by a frame.
                    let lasting = Expression::new(K::Literal(Literal::Boolean(true)), span);
                    let moved = call(
                        O::Resize,
                        vec![
                            held,
                            count,
                            int(size),
                            int(align),
                            piece(kind),
                            each,
                            lasting,
                        ],
                        span,
                    );
                    return vec![
                        S::Let {
                            name: at.clone(),
                            value_type: None,
                            value: slot,
                            span,
                        },
                        // Written as an owner is, so the slot's block holds
                        // the run's.
                        S::Evaluate {
                            value: call(O::Replace, vec![name(&at, span), moved], span),
                        },
                    ];
                }
                let Some(element) = element else {
                    return vec![S::Evaluate {
                        value: unsupported("a resize of what is not an owner of a run", span),
                    }];
                };
                let held = name(&self.runtime(&place.root), span);
                let (count, _, _) = self.expression(count);
                let (each, _, _) = self.expression(each);
                let (size, align) = self.layout(element);
                let kind = self.piece(element);
                let moved = call(
                    O::Resize,
                    vec![held, count, int(size), int(align), piece(kind), each],
                    span,
                );
                S::Assign {
                    name: self.runtime(&place.root),
                    value: self.settled(&place.root, moved, span),
                    span,
                }
            }
            // A move evaluated for nothing ends the life of the owner, so
            // its block goes with it, there and not when its frame ends.
            S::Evaluate { value } if is_release(&value) => {
                let (address, _, _) = self.released(&value).expect("just checked for it");
                S::Evaluate {
                    value: call(O::Free, vec![address], value.span),
                }
            }
            S::Evaluate { value } => S::Evaluate {
                value: self.expression(&value).0,
            },
            S::Push { list, value } => S::Push {
                list: self.expression(&list).0,
                value: self.escaping(&value),
            },
            S::Raise { value } => S::Raise {
                value: value.map(|v| self.expression(&v).0),
            },
            S::Remove { container, key } => S::Remove {
                container: self.expression(&container).0,
                key: self.expression(&key).0,
            },
            S::Spread { from, exclude } => S::Spread {
                from: self.expression(&from).0,
                exclude,
            },
            S::Match { scrutinee, arms } => S::Match {
                scrutinee: self.expression(&scrutinee).0,
                arms: arms
                    .into_iter()
                    .map(|arm| uast_semantic::MatchArm {
                        pattern: arm.pattern,
                        guard: arm.guard.map(|g| self.expression(&g).0),
                        body: self.nested(arm.body),
                    })
                    .collect(),
            },
            S::Defer { body } => S::Defer {
                body: self.nested(body),
            },
            S::TypedTry {
                body,
                handlers,
                finally_body,
            } => S::TypedTry {
                body: self.nested(body),
                handlers: handlers
                    .into_iter()
                    .map(|h| {
                        self.scopes.push(HashMap::new());
                        if let (Some(name), Some(ty)) = (&h.name, h.exception_type)
                            && let Some(scope) = self.scopes.last_mut()
                        {
                            scope.insert(name.clone(), Variable::Value(ty));
                        }
                        let body = h.body.into_iter().flat_map(|s| self.statement(s)).collect();
                        self.scopes.pop();
                        uast_semantic::TypedHandler {
                            exception_type: h.exception_type,
                            name: h.name,
                            body,
                        }
                    })
                    .collect(),
                finally_body: self.nested(finally_body),
            },
            S::TypedRaise { value } => {
                let span = value.span;
                let (mut v, ty, _) = self.expression(&value);
                if let Some(ty) = ty {
                    if self.is_memory_aggregate(ty) || self.owns(ty) {
                        v = call(O::Persist, vec![v], span);
                    }
                    S::Evaluate {
                        value: call(O::TypedRaise, vec![v, string(&encode_value_type(ty))], span),
                    }
                } else {
                    S::TypedRaise { value: v }
                }
            }
            S::VolatileStore {
                address,
                value,
                order,
            } => {
                // Lower volatile store to byte-addressed memory store.
                let span = value.span;
                let (address, _, _) = self.expression(&address);
                let (value, ty, _) = self.expression(&value);
                let Some(ty) = ty else {
                    return vec![S::Evaluate {
                        value: unsupported("volatile store of unknown type", span),
                    }];
                };
                return vec![self.write(address, ty, value, order, span)];
            }
            S::Fence { .. } => S::Fence {
                ordering: uast_semantic::MemoryOrdering::SeqCst,
            },
            S::MapInsert { map, key, value } => S::MapInsert {
                map: self.expression(&map).0,
                key: self.escaping(&key),
                value: self.escaping(&value),
            },
            S::SetInsert { set, value } => S::SetInsert {
                set: self.expression(&set).0,
                value: self.escaping(&value),
            },
            S::ContainerRemove { container, key } => S::ContainerRemove {
                container: self.expression(&container).0,
                key: self.expression(&key).0,
            },
            S::Select { arms, default_body } => S::Select {
                arms: arms
                    .into_iter()
                    .map(|arm| {
                        let (channel, ch_ty, _) = self.expression(&arm.channel);
                        let send_value = arm.send_value.map(|v| self.escaping(&v));
                        let elem_ty = match ch_ty {
                            Some(ValueType::Aggregate(id) | ValueType::Reference(id)) => {
                                match self.shape.definition(id) {
                                    Some(TypeDefinition::Channel { element, .. }) => Some(*element),
                                    _ => None,
                                }
                            }
                            _ => None,
                        };
                        self.scopes.push(HashMap::new());
                        if let (Some(binding), Some(ty)) = (&arm.binding, elem_ty)
                            && let Some(scope) = self.scopes.last_mut()
                        {
                            scope.insert(binding.clone(), Variable::Value(ty));
                        }
                        let body = arm
                            .body
                            .into_iter()
                            .flat_map(|s| self.statement(s))
                            .collect();
                        self.scopes.pop();
                        uast_semantic::SelectArm {
                            channel,
                            binding: arm.binding,
                            send_value,
                            body,
                        }
                    })
                    .collect(),
                default_body: default_body.map(|b| self.nested(b)),
            },
            other @ (S::Break { .. }
            | S::Continue { .. }
            | S::Goto { .. }
            | S::Label { .. }
            | S::Unbind { .. }) => other,
        }]
    }

    /// A loop's body lowered so that each iteration's blocks end before the
    /// next begins (and those of an iteration a `continue` cut short),
    /// with the binding of the depth below them, set before the loop.
    fn iterated(
        &mut self,
        body: Vec<Statement>,
        span: Span,
    ) -> (String, Statement, Vec<Statement>) {
        let depth = self.made("loop");
        let mut lowered = vec![
            leave(&depth, None, span),
            Statement::Evaluate {
                value: call(O::Enter, vec![], span),
            },
        ];
        lowered.extend(self.nested(body));
        let set = Statement::Let {
            name: depth.clone(),
            value_type: Some(ValueType::Integer),
            value: call(O::Depth, vec![], span),
            span,
        };
        (depth, set, lowered)
    }

    /// Whether `ty` is a byte-addressed C record or fixed array (held in
    /// the machine memory heap rather than directly as a `Value`).
    fn is_memory_aggregate(&self, ty: ValueType) -> bool {
        matches!(
            ty,
            ValueType::Aggregate(id)
                if matches!(
                    self.shape.definition(id),
                    Some(TypeDefinition::Record { .. } | TypeDefinition::Array { .. })
                )
        )
    }

    /// A value stored where the frames do not reach, as a list's element
    /// is: a record or array is a copy no frame ends.
    fn escaping(&mut self, e: &Expression) -> Expression {
        let span = e.span;
        let (value, ty, fresh) = self.expression(e);
        match ty {
            Some(ty) if self.is_memory_aggregate(ty) => {
                call(O::Persist, vec![self.owned(value, ty, fresh, span)], span)
            }
            _ => value,
        }
    }

    /// The address of the owner a release moves out of, when `e` is one:
    /// a move evaluated for nothing ends the life of the value there, so
    /// its block is the one to free.
    fn released(&mut self, e: &Expression) -> Option<Lowered> {
        match &e.kind {
            // Out of a variable the owner is the address it held; out of
            // a part of a value it is taken, which leaves the part empty.
            K::Move { .. } => Some(self.expression(e)),
            _ => None,
        }
    }

    /// A record or array `value` as a block of its own: itself when it is
    /// new, a copy of it otherwise. What the parts of the value own goes
    /// with it: the new block holds their blocks.
    fn owned(&self, value: Expression, ty: ValueType, fresh: bool, span: Span) -> Expression {
        if fresh {
            return value;
        }
        let (size, align) = self.layout(ty);
        let copy = call(O::Clone, vec![value, int(size), int(align)], span);
        self.holding(copy, ty, span)
    }

    /// The block at `address`, new or newly filled with a value of `ty`,
    /// holding the blocks the owners in that value reach.
    fn holding(&self, address: Expression, ty: ValueType, span: Span) -> Expression {
        let owners = self.owners(ty);
        if owners.is_empty() {
            return address;
        }
        let mut arguments = vec![address];
        arguments.extend(owners.into_iter().map(int));
        call(O::Hold, arguments, span)
    }

    /// The offset in a value of the record `id` of its field `name`, the
    /// first so named, and its type ([`Program::field_offset`]): from an
    /// index of the record's fields by name, made in one walk of them the
    /// first time one is asked for.
    fn field(&self, id: uast_semantic::TypeId, name: &str) -> Option<(u64, ValueType)> {
        let found = self.fields_of.borrow().get(&id).cloned();
        let fields = match found {
            Some(fields) => fields,
            None => {
                let mut fields = HashMap::new();
                if let (
                    Some(TypeDefinition::Record {
                        fields: declared, ..
                    }),
                    Some(offsets),
                ) = (self.shape.definition(id), self.field_offsets(id))
                {
                    for (field, at) in declared.iter().zip(offsets) {
                        fields.entry(field.name.clone()).or_insert(at);
                    }
                }
                let fields = std::rc::Rc::new(fields);
                self.fields_of.borrow_mut().insert(id, fields.clone());
                fields
            }
        };
        fields.get(name).copied()
    }

    /// Where in a value of `ty` its owners lie: the offset of each, in
    /// the order its fields and elements lie. Kept for each type asked
    /// for, and found from the parts that hold owners each record or
    /// array has one step down, kept for each, walked down from `ty` with
    /// a list of what is left to walk, not a call for each record on the
    /// way, however deep the owners are. A type walked through is not
    /// kept, so that
    /// what is kept of a chain of nested records is linear in them, where
    /// every owner of each record in it was.
    pub(super) fn owners(&self, ty: ValueType) -> Vec<u64> {
        if let Some(found) = self.owners_of.borrow().get(&ty) {
            return found.to_vec();
        }
        let found = self.owners_walked(ty);
        #[cfg(test)]
        KEPT.with(|kept| kept.set(kept.get() + found.len()));
        self.owners_of
            .borrow_mut()
            .insert(ty, std::rc::Rc::from(found.as_slice()));
        found
    }

    /// [`owners`](Self::owners), walked down from `ty` and kept nowhere:
    /// an array's element walked once for all its elements. Each walk, of
    /// `ty` and of the element of each array on the way, is a list of what
    /// is left to walk and the offsets found so far, kept on the heap with
    /// the walks it is part of, not a call for each: so an array nested in
    /// a hundred thousand others is walked on a thread with little stack.
    fn owners_walked(&self, ty: ValueType) -> Vec<u64> {
        // A value that holds no owner is passed over: no walk down it, at
        // each place its type occurs.
        if !self.contributes(ty) {
            return vec![];
        }
        // The walks under way, the innermost last: what is left to walk
        // in each, the next last, each part with where it starts in the
        // value walked; the offsets found in it; and, for the walk of an
        // array's element, where in the walk it is part of the array
        // starts, how many elements it has and how far apart they are.
        let mut walks = vec![Walk {
            walking: vec![(ty, 0u64)],
            found: vec![],
            array: None,
        }];
        loop {
            let Some(walk) = walks.last_mut() else {
                return vec![];
            };
            let Some((ty, at)) = walk.walking.pop() else {
                // The walk is done: an element's offsets are each
                // element's, in the walk it is part of.
                let Some(done) = walks.pop() else {
                    return vec![];
                };
                let (Some(outer), Some((start, length, size))) = (walks.last_mut(), done.array)
                else {
                    return done.found;
                };
                for i in 0..length {
                    outer
                        .found
                        .extend(done.found.iter().map(|offset| start + i * size + offset));
                }
                continue;
            };
            #[cfg(test)]
            WALKED.with(|walked| walked.set(walked.get() + 1));
            if self.owns(ty) {
                walk.found.push(at);
                continue;
            }
            let ValueType::Aggregate(id) = ty else {
                continue;
            };
            match &*self.owner_parts(id) {
                OwnerParts::Record(parts) => {
                    walk.walking.extend(
                        parts
                            .iter()
                            .rev()
                            .filter(|(_, part)| self.contributes(*part))
                            .map(|(offset, part)| (*part, at + offset)),
                    );
                }
                // What is left to walk lies after the array: its element
                // is walked first, once, from its start.
                OwnerParts::Array {
                    element,
                    length,
                    size,
                } => {
                    if *length > 0 && self.contributes(*element) {
                        walks.push(Walk {
                            walking: vec![(*element, 0)],
                            found: vec![],
                            array: Some((at, *length, *size)),
                        });
                    }
                }
                OwnerParts::None => {}
            }
        }
    }

    /// The parts of a value of the record or array `id` that hold owners,
    /// one step down, found once for each: from the offsets of a
    /// record's fields found in one walk of them.
    fn owner_parts(&self, id: uast_semantic::TypeId) -> std::rc::Rc<OwnerParts> {
        if let Some(found) = self.owner_parts.borrow().get(&id) {
            return found.clone();
        }
        let ty = ValueType::Aggregate(id);
        let parts = match self.shape.definition(id) {
            _ if !self.owning.holds_owner(ty) => OwnerParts::None,
            Some(TypeDefinition::Record { .. }) => OwnerParts::Record(
                self.field_offsets(id)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(_, part)| self.owning.holds_owner(*part))
                    .collect(),
            ),
            Some(TypeDefinition::Array { element, length }) => OwnerParts::Array {
                element: *element,
                length: *length,
                size: self.layout(*element).0,
            },
            _ => OwnerParts::None,
        };
        #[cfg(test)]
        KEPT.with(|kept| {
            kept.set(
                kept.get()
                    + match &parts {
                        OwnerParts::Record(parts) => parts.len(),
                        OwnerParts::Array { .. } => 1,
                        OwnerParts::None => 0,
                    },
            )
        });
        let parts = std::rc::Rc::new(parts);
        self.owner_parts.borrow_mut().insert(id, parts.clone());
        parts
    }

    /// Whether a value of `ty` holds an owner anywhere: an owned reference
    /// itself, or a record or an array with one in it, at a length of at
    /// least one. Kept once for each record or array asked, so that what
    /// holds none is found once, not once for each path down to it; and
    /// found with a list of the records and arrays it is finding, each with
    /// the place of its next part, kept on the heap and not on the stack,
    /// so that a record nested in a hundred thousand others is found on a
    /// thread with little stack. A record or an array found to hold an
    /// owner is so as soon as one part is: what is left of it is not
    /// looked at. One that holds itself, which no value can be, is held to
    /// hold none while it is found, so that finding it ends.
    fn contributes(&self, ty: ValueType) -> bool {
        let ValueType::Aggregate(id) = ty else {
            return self.owns(ty);
        };
        if let Some(found) = self.contributes.borrow().get(&id) {
            return *found;
        }
        self.contributes.borrow_mut().insert(id, false);
        let mut finding = vec![(id, 0usize)];
        while let Some(&(at, next)) = finding.last() {
            let part = match &*self.owner_parts(at) {
                OwnerParts::None => None,
                OwnerParts::Record(parts) => parts.get(next).map(|(_, part)| *part),
                OwnerParts::Array {
                    element, length, ..
                } => (*length > 0 && next == 0).then_some(*element),
            };
            // Every part is looked at, and none holds an owner.
            let Some(part) = part else {
                finding.pop();
                continue;
            };
            let found = match part {
                ValueType::Aggregate(inner) => {
                    let known = self.contributes.borrow().get(&inner).copied();
                    match known {
                        Some(found) => found,
                        None => {
                            self.contributes.borrow_mut().insert(inner, false);
                            finding.push((inner, 0));
                            continue;
                        }
                    }
                }
                part => self.owns(part),
            };
            if found {
                self.contributes.borrow_mut().insert(at, true);
                finding.pop();
            } else if let Some(top) = finding.last_mut() {
                top.1 = next + 1;
            }
        }
        self.contributes.borrow().get(&id).copied().unwrap_or(false)
    }

    /// How many offsets of owners, and parts that hold owners, the
    /// lowerings on this thread have kept, each time they kept one: an
    /// offset of a type asked for, and a field or an array's element of
    /// a type walked through.
    #[cfg(test)]
    pub(crate) fn kept() -> usize {
        KEPT.with(std::cell::Cell::get)
    }

    /// How many steps [`owners_walked`](Self::owners_walked) has taken on
    /// this thread, one for each part popped off what is left to walk: a
    /// walk that goes down each path of a chain counts each path, and one
    /// that passes over a part holding no owner counts it once.
    #[cfg(test)]
    pub(crate) fn walked() -> usize {
        WALKED.with(std::cell::Cell::get)
    }

    /// Writes `value` of `ty` to the memory at `address`.
    fn write(
        &self,
        address: Expression,
        ty: ValueType,
        value: Expression,
        order: Option<ByteOrder>,
        span: Span,
    ) -> Statement {
        let value = match self.scalar(ty) {
            // An owner written over ends what the one before it reached,
            // and the block written to holds the new one's.
            Some(_) if self.owns(ty) => call(O::Replace, vec![address, value], span),
            Some(kind) => {
                let op = if order == Some(ByteOrder::Big) {
                    O::StoreBig
                } else {
                    O::Store
                };
                call(op, vec![scalar(kind), address, value], span)
            }
            None if matches!(ty, ValueType::Aggregate(_)) => {
                let (size, _) = self.layout(ty);
                let owners = self.owners(ty);
                if owners.is_empty() {
                    call(O::Copy, vec![address, value, int(size)], span)
                } else {
                    // A value with owners in it moves in, as an owner does.
                    let mut arguments = vec![address, value, int(size)];
                    arguments.extend(owners.into_iter().map(int));
                    call(O::Give, arguments, span)
                }
            }
            None => call(
                O::Unsupported,
                vec![string(&format!("memory holding a {ty:?}"))],
                span,
            ),
        };
        Statement::Evaluate { value }
    }

    /// The address of `place` and the type there, when it is in memory: a
    /// cell, or a part of a record or array.
    fn place(&mut self, place: &Place, span: Span) -> Option<(Expression, ValueType)> {
        let variable = self.variable(&place.root)?;
        let ty = variable.value_type();
        if let Variable::Value(ty) = variable
            && let Some((Projection::Target, rest)) = place.path.split_first()
        {
            // The variable holds a reference: the address of its target.
            let mut ty = self.access_target(ty)?;
            let (mut address, _, _) = self.expression(&name(&place.root, span));
            for step in rest {
                (address, ty) = self.project(address, ty, step, span)?;
            }
            return Some((address, ty));
        }
        if let Variable::Value(ty) = variable
            && !matches!(ty, ValueType::Aggregate(_))
        {
            // A variable holding a scalar, or a dynamic value.
            return None;
        }
        let mut address = name(&self.runtime(&place.root), span);
        let mut ty = ty;
        for step in &place.path {
            (address, ty) = self.project(address, ty, step, span)?;
        }
        Some((address, ty))
    }

    /// The type of what `path` reaches from the variable `root`, read
    /// from the types alone.
    fn reached(&self, root: &str, path: &[Projection]) -> Option<ValueType> {
        let mut ty = self.variable(root)?.value_type();
        for step in path {
            ty = match step {
                Projection::Target => self.access_target(ty)?,
                Projection::Field(field) => {
                    let ValueType::Aggregate(id) = ty else {
                        return None;
                    };
                    self.field(id, field)?.1
                }
                Projection::Index(_) => {
                    let ValueType::Aggregate(id) = ty else {
                        return None;
                    };
                    match self.shape.definition(id)? {
                        TypeDefinition::Array { element, .. }
                        | TypeDefinition::Run { element, .. } => *element,
                        _ => return None,
                    }
                }
                Projection::TupleIndex(idx) => {
                    let ValueType::Aggregate(id) = ty else {
                        return None;
                    };
                    match self.shape.definition(id)? {
                        TypeDefinition::Tuple { elements } => *elements.get(*idx)?,
                        _ => return None,
                    }
                }
            };
        }
        Some(ty)
    }

    /// What a reference of type `ty` reaches, when it is one to an access.
    fn access_target(&self, ty: ValueType) -> Option<ValueType> {
        let ValueType::Reference(id) = ty else {
            return None;
        };
        match self.shape.definition(id)? {
            TypeDefinition::Access { target, .. } => Some(*target),
            _ => None,
        }
    }

    fn optional_inner(&self, ty: ValueType) -> Option<ValueType> {
        let (ValueType::Aggregate(id) | ValueType::Reference(id)) = ty else {
            return None;
        };
        match self.shape.definition(id)? {
            TypeDefinition::Optional { value } => Some(*value),
            _ => None,
        }
    }

    /// How a value of `ty` lies in memory, when it is one scalar: a
    /// reference to an access is the address of what it reaches, and one
    /// to an interface that address with which implementation above it,
    /// sixteen bytes.
    fn scalar(&self, ty: ValueType) -> Option<Scalar> {
        Scalar::of(ty).or_else(|| {
            let target = self.access_target(ty)?;
            Some(if self.shape.interface(target).is_some() {
                Scalar::Integer {
                    bits: 128,
                    signed: false,
                }
            } else {
                Scalar::Pointer
            })
        })
    }

    /// How a value of `ty` is written into a block: as its scalar, or as
    /// its bytes copied.
    fn piece(&self, ty: ValueType) -> Piece {
        match self.scalar(ty) {
            Some(kind) => Piece::Scalar(kind),
            None => Piece::Bytes(self.layout(ty).0),
        }
    }

    /// Whether `ty` is a reference that owns what it reaches.
    fn owns(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Reference(id) if matches!(
            self.shape.definition(id),
            Some(TypeDefinition::Access { hold: uast_semantic::Hold::Owned, .. })
        ))
    }

    /// A place the lowering does not hold in memory, its indices lowered.
    fn dynamic_place(&mut self, place: Place) -> Place {
        Place {
            root: place.root,
            path: place
                .path
                .into_iter()
                .map(|step| match step {
                    Projection::Index(i) => Projection::Index(self.expression(&i).0),
                    field => field,
                })
                .collect(),
        }
    }

    /// The address of the part of the record or array at `address` (of
    /// type `ty`) that `step` reaches, and its type; or of what the
    /// reference at `address` reaches.
    fn project(
        &mut self,
        address: Expression,
        ty: ValueType,
        step: &Projection,
        span: Span,
    ) -> Option<(Expression, ValueType)> {
        if let Projection::Target = step {
            // The reference held there is the address of its target; one
            // that reaches nothing is null, in no block.
            let target = self.access_target(ty)?;
            return Some((self.read(address, ty, None, span), target));
        }
        let ValueType::Aggregate(id) = ty else {
            return None;
        };
        // What an index reaches the elements of: an array, with its
        // length, or a run. The definition is read where it is, not
        // copied with every field of a record for each step.
        let (element, length) = match (self.shape.definition(id)?, step) {
            (TypeDefinition::Record { .. }, Projection::Field(field)) => {
                let (offset, field_ty) = self.field(id, field)?;
                return Some((add(address, int(offset), span), field_ty));
            }
            (TypeDefinition::Array { element, length }, Projection::Index(_)) => {
                (*element, Some(*length))
            }
            (TypeDefinition::Run { element, .. }, Projection::Index(_)) => (*element, None),
            _ => return None,
        };
        let Projection::Index(index) = step else {
            return None;
        };
        let (index, _, _) = self.expression(index);
        let (size, _) = self.layout(element);
        match length {
            Some(length) => {
                let checked = call(O::Index, vec![index, int(length)], span);
                let offset = binary(BinaryOp::Multiply, checked, int(size), span);
                Some((add(address, offset, span), element))
            }
            // A run starts where its reference says, and has the elements
            // that lie in the block it starts in.
            None => Some((
                call(O::Element, vec![address, index, int(size)], span),
                element,
            )),
        }
    }

    /// Reads the value of `ty` at `address`: a scalar is loaded, a record or
    /// array is the address of its bytes.
    fn read(
        &self,
        address: Expression,
        ty: ValueType,
        order: Option<ByteOrder>,
        span: Span,
    ) -> Expression {
        match self.scalar(ty) {
            Some(kind) => {
                let op = if order == Some(ByteOrder::Big) {
                    O::LoadBig
                } else {
                    O::Load
                };
                call(op, vec![scalar(kind), address], span)
            }
            None => address,
        }
    }

    fn expression(&mut self, e: &Expression) -> Lowered {
        let span = e.span;
        let rebuilt = |kind| Expression::new(kind, span);
        match &e.kind {
            K::Literal(literal) => (e.clone(), literal_type(literal), false),
            K::Name(n) => match self.variable(n) {
                Some(Variable::Cell(ty)) => (
                    self.read(name(&self.runtime(n), span), ty, None, span),
                    Some(ty),
                    false,
                ),
                Some(Variable::Value(ty)) => (name(&self.runtime(n), span), Some(ty), false),
                None => (e.clone(), None, false),
            },
            K::Binary { op, left, right } => {
                let (l, a, _) = self.expression(left);
                let (r, b, _) = self.expression(right);
                self.binary(*op, l, a, r, b, span)
            }
            K::Unary { op, operand } => {
                let (value, ty, _) = self.expression(operand);
                let out = rebuilt(K::Unary {
                    op: *op,
                    operand: Box::new(value),
                });
                match (op, ty) {
                    (UnaryOp::Not, _) => (out, Some(ValueType::Boolean), false),
                    (UnaryOp::Negate, Some(ty @ ValueType::Fixed { bits, signedness })) => {
                        let K::Unary { operand, .. } = out.kind else {
                            unreachable!("a unary operation")
                        };
                        (
                            fixed(O::Negate, vec![*operand], bits, signedness, span),
                            Some(ty),
                            false,
                        )
                    }
                    (UnaryOp::BitNot, Some(ty @ ValueType::Fixed { bits, signedness })) => {
                        (wrap(out, bits, signedness, span), Some(ty), false)
                    }
                    (_, ty) => (out, ty, false),
                }
            }
            K::Call {
                function,
                arguments,
            } => {
                let arguments = arguments.iter().map(|a| self.expression(a).0).collect();
                let ty = self.returns.get(function).copied();
                if let Some(operation) = self.libc.get(function) {
                    return (call(*operation, arguments, span), ty, false);
                }
                (
                    rebuilt(K::Call {
                        function: function.clone(),
                        arguments,
                    }),
                    ty,
                    true,
                )
            }
            K::Convert { to, value } => {
                let (value, from, _) = self.expression(value);
                // A mathematical integer must fit; a `Fixed` source or a
                // float is cut to the width.
                let fit = |value, bits, signedness| {
                    if from == Some(ValueType::Integer) {
                        fixed(O::Narrow, vec![value], bits, signedness, span)
                    } else {
                        wrap(value, bits, signedness, span)
                    }
                };
                let out = match *to {
                    ValueType::Fixed { bits, signedness } => fit(value, bits, signedness),
                    ValueType::Pointer => fit(value, 64, Signedness::Unsigned),
                    ValueType::Vector { .. } => unsupported("a vector", span),
                    // A `Fixed` source read as its signedness says.
                    ValueType::Float => match from {
                        Some(ValueType::Fixed { bits, signedness }) => {
                            fixed(O::ToFloat, vec![value], bits, signedness, span)
                        }
                        // A binary32 float is held as its binary64 value.
                        Some(ValueType::Float32) => value,
                        _ => rebuilt(K::Convert {
                            to: ValueType::Float,
                            value: Box::new(value),
                        }),
                    },
                    ValueType::Float32 => match from {
                        Some(ValueType::Fixed { bits, signedness }) => {
                            fixed(O::ToFloat32, vec![value], bits, signedness, span)
                        }
                        Some(ValueType::Float32) => value,
                        _ => rebuilt(K::Convert {
                            to: ValueType::Float32,
                            value: Box::new(value),
                        }),
                    },
                    // A reference that may be null holds the address the
                    // one that is never null held.
                    to if self.access_target(to).is_some() => value,
                    to => rebuilt(K::Convert {
                        to,
                        value: Box::new(value),
                    }),
                };
                (out, Some(*to), false)
            }
            K::Load {
                value_type,
                address,
                order,
            } => {
                let (address, _, _) = self.expression(address);
                (
                    self.read(address, *value_type, *order, span),
                    Some(*value_type),
                    false,
                )
            }
            K::Field { value, field } => {
                let (base, ty, _) = self.expression(value);
                match ty.and_then(|ty| {
                    self.project(base.clone(), ty, &Projection::Field(field.clone()), span)
                }) {
                    Some((address, ty)) => (self.read(address, ty, None, span), Some(ty), false),
                    None => (
                        rebuilt(K::Field {
                            value: Box::new(base),
                            field: field.clone(),
                        }),
                        None,
                        false,
                    ),
                }
            }
            K::Index { value, index } => {
                let (base, ty, _) = self.expression(value);
                if matches!(ty, Some(ValueType::Vector { .. })) {
                    return (unsupported("a vector", span), None, false);
                }
                let projected = match ty {
                    Some(ty @ ValueType::Aggregate(_)) => self.project(
                        base.clone(),
                        ty,
                        &Projection::Index((**index).clone()),
                        span,
                    ),
                    _ => None,
                };
                match projected {
                    Some((address, ty)) => (self.read(address, ty, None, span), Some(ty), false),
                    None => {
                        let (index, _, _) = self.expression(index);
                        (
                            rebuilt(K::Index {
                                value: Box::new(base),
                                index: Box::new(index),
                            }),
                            None,
                            false,
                        )
                    }
                }
            }
            K::Record { value_type, fields } => {
                let ty = *value_type;
                let mut parts = vec![];
                if let ValueType::Aggregate(id) = ty {
                    for (field, value) in fields {
                        let (value, _, _) = self.expression(value);
                        if let Some((offset, field_ty)) = self.field(id, field) {
                            parts.push((offset, field_ty, value));
                        }
                    }
                }
                (self.build(ty, parts, span), Some(ty), true)
            }
            K::Array {
                value_type,
                elements,
            } => {
                let ty = *value_type;
                if matches!(ty, ValueType::Vector { .. }) {
                    return (unsupported("a vector", span), None, false);
                }
                let mut parts = vec![];
                let element = match ty {
                    ValueType::Aggregate(id) => match self.shape.definition(id) {
                        Some(TypeDefinition::Array { element, .. }) => Some(*element),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(element) = element {
                    let (size, _) = self.layout(element);
                    for (at, value) in elements {
                        let (value, _, _) = self.expression(value);
                        parts.push((at * size, element, value));
                    }
                }
                (self.build(ty, parts, span), Some(ty), true)
            }
            K::Zero(ty) => {
                let out = match ty {
                    ValueType::Fixed { .. } | ValueType::Pointer | ValueType::Integer => {
                        rebuilt(K::Literal(Literal::Integer("0".into())))
                    }
                    // A reference that reaches nothing is the null address.
                    ValueType::Reference(_) if self.access_target(*ty).is_some() => {
                        rebuilt(K::Literal(Literal::Integer("0".into())))
                    }
                    ValueType::Float | ValueType::Float32 => {
                        rebuilt(K::Literal(Literal::Float("0.0".into())))
                    }
                    ValueType::Boolean => rebuilt(K::Literal(Literal::Boolean(false))),
                    ValueType::Aggregate(_) => {
                        return (self.build(*ty, vec![], span), Some(*ty), true);
                    }
                    _ => e.clone(),
                };
                (out, Some(*ty), false)
            }
            // A reference to an access is the address of what it reaches.
            K::Borrow { place, value_type } => match self.place(place, span) {
                // A value of a record lent as an interface: the
                // reference holds which implementation it is lent as,
                // above its address.
                Some((address, ValueType::Aggregate(of)))
                    if let Some(ValueType::Aggregate(interface)) =
                        self.access_target(*value_type)
                        && interface != of
                        && let Some(&index) = self.implemented.get(&(interface, of)) =>
                {
                    // What a reference that may reach nothing reaches,
                    // lent whole as one that may reach nothing: where
                    // it reaches nothing, so does what is lent, wherever
                    // that reference is held. The address it holds is
                    // read once.
                    let nullable = |ty: ValueType| {
                        matches!(
                            ty,
                            ValueType::Reference(id) if matches!(
                                self.shape.definition(id),
                                Some(TypeDefinition::Access { nullable: true, .. })
                            )
                        )
                    };
                    let may_be_none = nullable(*value_type)
                        && matches!(
                            place.path.split_last(),
                            Some((Projection::Target, before))
                                if self.reached(&place.root, before).is_some_and(nullable)
                        );
                    let lent = match super::interfaces::mark(index) {
                        Some(mark) if may_be_none => call(O::Mark, vec![address, wide(mark)], span),
                        Some(mark) => add(address, wide(mark), span),
                        None => unsupported(
                            "a reference to an interface with more implementations than \
                             a reference numbers",
                            span,
                        ),
                    };
                    (lent, Some(*value_type), false)
                }
                Some((address, _)) => (address, Some(*value_type), false),
                None => (
                    unsupported(
                        &format!("a reference to {}, which is not in memory", place.root),
                        span,
                    ),
                    Some(*value_type),
                    false,
                ),
            },
            // An owner moved out of its variable is the address it held.
            K::Move { place } if place.path.is_empty() => {
                let held = Expression::new(K::Name(place.root.clone()), span);
                self.expression(&held)
            }
            // Moved out of a part of a value: the part holds nothing
            // after, and the block is the frame's until it is moved on.
            K::Move { place } => match self.place(place, span) {
                Some((address, ty)) if self.owns(ty) => {
                    (call(O::Take, vec![address], span), Some(ty), false)
                }
                _ => (
                    unsupported("a move out of what does not hold an owner", span),
                    None,
                    false,
                ),
            },
            // A new value an owner holds is a block of its own, in the
            // frame of the owner: it ends with that frame, as the value
            // ends with the owner's scope, unless the owner is moved out
            // to a caller (`Return` keeps it) or into a call (the function
            // called adopts it) or released first.
            // A new run is one block of its elements, held as any new
            // value an owner holds is.
            K::Own { value, value_type } if matches!(value.kind, K::Repeat { .. }) => {
                let K::Repeat {
                    value: each,
                    count,
                    value_type: run,
                } = &value.kind
                else {
                    return (unsupported("a run", span), None, false);
                };
                let element = match run {
                    ValueType::Aggregate(id) => match self.shape.definition(*id) {
                        Some(TypeDefinition::Run { element, .. }) => Some(*element),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(element) = element else {
                    return (unsupported("a run of no element type", span), None, false);
                };
                // The value first, then the count, as the two are written.
                let (each, _, _) = self.expression(each);
                let (count, _, _) = self.expression(count);
                let (size, align) = self.layout(element);
                let kind = self.piece(element);
                (
                    call(
                        O::Repeat,
                        vec![each, count, int(size), int(align), piece(kind)],
                        span,
                    ),
                    Some(*value_type),
                    false,
                )
            }
            K::Resize { .. } => (unsupported("a resize used for a value", span), None, false),
            K::Repeat { .. } => (
                unsupported("a run made where no owner takes it", span),
                None,
                false,
            ),
            K::Own { value, value_type } => {
                let (value, _, _) = self.expression(value);
                match self.access_target(*value_type) {
                    Some(target) => (
                        self.build(target, vec![(0, target, value)], span),
                        Some(*value_type),
                        false,
                    ),
                    None => (
                        unsupported("a new value for what is not an owner", span),
                        Some(*value_type),
                        false,
                    ),
                }
            }
            K::Target { reference } => {
                let (address, ty, _) = self.expression(reference);
                match ty.and_then(|ty| self.access_target(ty)) {
                    Some(target) => (self.read(address, target, None, span), Some(target), false),
                    None => (
                        unsupported("the target of a value that is not a reference", span),
                        None,
                        false,
                    ),
                }
            }
            // A run that is never written, there for as long as the
            // program runs: one block for each text, made before anything
            // else is.
            K::Text { bytes, value_type } => {
                let at = match self.texts.iter().position(|text| text == bytes) {
                    Some(at) => at,
                    None => {
                        self.texts.push(bytes.clone());
                        self.texts.len() - 1
                    }
                };
                (name(&format!("{TEXT}{at}"), span), Some(*value_type), false)
            }
            K::Measure { place, value_type } => {
                let measured = self.place(place, span).and_then(|(address, ty)| {
                    let ValueType::Aggregate(id) = ty else {
                        return None;
                    };
                    let (element, within) = match self.shape.definition(id)? {
                        TypeDefinition::Run { element, .. } => (*element, None),
                        TypeDefinition::Array { element, length } => (*element, Some(*length)),
                        _ => return None,
                    };
                    let (size, _) = self.layout(element);
                    let mut arguments = vec![address, int(size)];
                    arguments.extend(within.map(int));
                    Some(call(O::Measure, arguments, span))
                });
                match measured {
                    Some(measured) => (measured, Some(*value_type), false),
                    None => (
                        unsupported("a measure of what is not a run or an array in memory", span),
                        Some(*value_type),
                        false,
                    ),
                }
            }
            // The run an owner reaches starts its block, which knows its
            // size; a borrow may reach part of a block, so it is not
            // counted here.
            K::Count { place, value_type } | K::Duplicate { place, value_type } => {
                let mut run = place.clone();
                run.path.push(uast_semantic::Projection::Target);
                let owner = self
                    .reached(&place.root, &place.path)
                    .is_some_and(|ty| self.owns(ty));
                let reached = self
                    .place(&run, span)
                    .filter(|_| owner)
                    .and_then(|(address, ty)| {
                        let ValueType::Aggregate(id) = ty else {
                            return None;
                        };
                        let TypeDefinition::Run { element, .. } = self.shape.definition(id)? else {
                            return None;
                        };
                        Some((address, *element))
                    });
                let duplicate = matches!(e.kind, K::Duplicate { .. });
                match reached {
                    Some((address, element)) => {
                        let (size, align) = self.layout(element);
                        let (operation, measure) = if duplicate {
                            (O::Duplicate, align)
                        } else {
                            (O::Count, size)
                        };
                        let mut out = call(operation, vec![address, int(measure)], span);
                        // A count is of its type's width, as Rust's cast
                        // of the length makes it.
                        if !duplicate && let ValueType::Fixed { bits, signedness } = *value_type {
                            out = wrap(out, bits, signedness, span);
                        }
                        (out, Some(*value_type), false)
                    }
                    None => (
                        unsupported("a count or duplicate of what no owner of a run holds", span),
                        Some(*value_type),
                        false,
                    ),
                }
            }
            K::Address(place) => match self.place(place, span) {
                Some((address, _)) => (address, Some(ValueType::Pointer), false),
                None => (
                    unsupported(
                        &format!("the address of {}, which is not in memory", place.root),
                        span,
                    ),
                    Some(ValueType::Pointer),
                    false,
                ),
            },
            K::Conditional {
                condition,
                then_value,
                else_value,
            } => {
                let (condition, _, _) = self.expression(condition);
                let (then_value, ty, a) = self.expression(then_value);
                let (else_value, _, b) = self.expression(else_value);
                (
                    rebuilt(K::Conditional {
                        condition: Box::new(condition),
                        then_value: Box::new(then_value),
                        else_value: Box::new(else_value),
                    }),
                    ty,
                    a && b,
                )
            }
            K::Assign { name: n, value } => {
                let (value, ty, _) = self.expression(value);
                match self.variable(n) {
                    Some(Variable::Cell(ty))
                    | Some(Variable::Value(ty @ ValueType::Aggregate(_))) => {
                        let Statement::Evaluate { value } =
                            self.write(name(&self.runtime(n), span), ty, value, None, span)
                        else {
                            unreachable!("a write is an evaluation");
                        };
                        // `store` gives the value it stored, `copy` the
                        // address it copied to.
                        (value, Some(ty), false)
                    }
                    _ => (
                        rebuilt(K::Assign {
                            name: n.clone(),
                            value: Box::new(value),
                        }),
                        ty,
                        false,
                    ),
                }
            }
            // The dynamic constructs keep their shape, their parts lowered.
            K::New { value_type, fields } => (
                rebuilt(K::New {
                    value_type: *value_type,
                    fields: fields
                        .iter()
                        .map(|(n, v)| (n.clone(), self.escaping(v)))
                        .collect(),
                }),
                Some(*value_type),
                false,
            ),
            K::Sequence {
                value_type,
                elements,
            } => (
                rebuilt(K::Sequence {
                    value_type: *value_type,
                    elements: elements.iter().map(|v| self.escaping(v)).collect(),
                }),
                Some(*value_type),
                false,
            ),
            K::Tuple { elements } => (
                rebuilt(K::Tuple {
                    elements: elements.iter().map(|v| self.escaping(v)).collect(),
                }),
                None,
                false,
            ),
            K::Map { entries } => (
                rebuilt(K::Map {
                    entries: entries
                        .iter()
                        .map(|(k, v)| (self.escaping(k), self.escaping(v)))
                        .collect(),
                }),
                None,
                false,
            ),
            K::Length { value, value_type } => (
                rebuilt(K::Length {
                    value: Box::new(self.expression(value).0),
                    value_type: *value_type,
                }),
                Some(*value_type),
                false,
            ),
            K::Invoke { callee, arguments } => {
                let callee = Box::new(self.expression(callee).0);
                let arguments = arguments
                    .iter()
                    .map(|a| match a {
                        Argument::Positional(v) => Argument::Positional(self.expression(v).0),
                        Argument::Keyword(n, v) => {
                            Argument::Keyword(n.clone(), self.expression(v).0)
                        }
                        Argument::Spread(v) => Argument::Spread(self.expression(v).0),
                        Argument::SpreadKeywords(v) => {
                            Argument::SpreadKeywords(self.expression(v).0)
                        }
                    })
                    .collect();
                (rebuilt(K::Invoke { callee, arguments }), None, false)
            }
            K::Slice {
                value,
                start,
                stop,
                step,
            } => {
                let mut part = |p: &Option<Box<Expression>>| {
                    p.as_ref().map(|p| Box::new(self.expression(p).0))
                };
                let (start, stop, step) = (part(start), part(stop), part(step));
                (
                    rebuilt(K::Slice {
                        value: Box::new(self.expression(value).0),
                        start,
                        stop,
                        step,
                    }),
                    None,
                    false,
                )
            }
            K::Namespace { body } => (
                rebuilt(K::Namespace {
                    body: self.nested(body.clone()),
                }),
                None,
                false,
            ),
            K::Class {
                name: n,
                bases,
                members,
                constructor,
            } => (
                rebuilt(K::Class {
                    name: n.clone(),
                    bases: bases.iter().map(|b| self.expression(b).0).collect(),
                    members: Box::new(self.expression(members).0),
                    constructor: constructor.clone(),
                }),
                None,
                false,
            ),
            K::VolatileLoad {
                value_type,
                address,
                order,
            } => {
                let (address, _, _) = self.expression(address);
                (
                    self.read(address, *value_type, *order, span),
                    Some(*value_type),
                    true,
                )
            }
            K::Atomic {
                op,
                address,
                value,
                expected,
                value_type,
                ..
            } => {
                let (address, _, _) = self.expression(address);
                let order = Some(self.shape.target_layout.endianness);
                match op {
                    uast_semantic::AtomicOp::Load => (
                        self.read(address, *value_type, order, span),
                        Some(*value_type),
                        true,
                    ),
                    uast_semantic::AtomicOp::Store => {
                        let v = value
                            .as_ref()
                            .map(|v| self.expression(v).0)
                            .unwrap_or_else(|| rebuilt(K::Zero(*value_type)));
                        let expr = match self.scalar(*value_type) {
                            Some(kind) => {
                                let op = if order == Some(ByteOrder::Big) {
                                    O::StoreBig
                                } else {
                                    O::Store
                                };
                                call(op, vec![scalar(kind), address, v], span)
                            }
                            None => unsupported("atomic store of non-scalar type", span),
                        };
                        (expr, Some(ValueType::Unit), false)
                    }
                    _ => {
                        let _ = expected;
                        (
                            unsupported("atomic RMW lowering in machine evaluator", span),
                            Some(*value_type),
                            false,
                        )
                    }
                }
            }
            K::CheckedBinary {
                op,
                left,
                right,
                mode,
                result_type,
            } => {
                let (l, a, _) = self.expression(left);
                let (r, b, _) = self.expression(right);
                let operand_ty = a.or(b).or_else(|| match (mode, result_type) {
                    (uast_semantic::ArithmeticMode::Checked, Some(rt)) => self.optional_inner(*rt),
                    (_, Some(rt)) => Some(*rt),
                    _ => None,
                });
                let fixed_width = match operand_ty {
                    Some(ValueType::Fixed { bits, signedness }) => {
                        Some((bits, signedness == Signedness::Signed))
                    }
                    Some(ValueType::Pointer) => Some((64, false)),
                    _ => None,
                };
                if let (Some((bits, signed)), Some(op_name)) =
                    (fixed_width, checked_binary_op_name(*op))
                {
                    return (
                        call(
                            O::CheckedBinary,
                            vec![
                                string(op_name),
                                string(arithmetic_mode_name(*mode)),
                                l,
                                r,
                                int(u64::from(bits)),
                                boolean(signed),
                            ],
                            span,
                        ),
                        result_type.or(operand_ty),
                        false,
                    );
                }
                (
                    rebuilt(K::CheckedBinary {
                        op: *op,
                        left: Box::new(l),
                        right: Box::new(r),
                        mode: *mode,
                        result_type: *result_type,
                    }),
                    result_type.or(a),
                    false,
                )
            }
            K::CheckedUnary {
                op,
                operand,
                mode,
                result_type,
            } => {
                let (v, a, _) = self.expression(operand);
                let operand_ty = a.or_else(|| match (mode, result_type) {
                    (uast_semantic::ArithmeticMode::Checked, Some(rt)) => self.optional_inner(*rt),
                    (_, Some(rt)) => Some(*rt),
                    _ => None,
                });
                let fixed_width = match operand_ty {
                    Some(ValueType::Fixed { bits, signedness }) => {
                        Some((bits, signedness == Signedness::Signed))
                    }
                    Some(ValueType::Pointer) => Some((64, false)),
                    _ => None,
                };
                if let (Some((bits, signed)), Some(op_name)) =
                    (fixed_width, checked_unary_op_name(*op))
                {
                    return (
                        call(
                            O::CheckedUnary,
                            vec![
                                string(op_name),
                                string(arithmetic_mode_name(*mode)),
                                v,
                                int(u64::from(bits)),
                                boolean(signed),
                            ],
                            span,
                        ),
                        result_type.or(operand_ty),
                        false,
                    );
                }
                (
                    rebuilt(K::CheckedUnary {
                        op: *op,
                        operand: Box::new(v),
                        mode: *mode,
                        result_type: *result_type,
                    }),
                    result_type.or(a),
                    false,
                )
            }
            K::Variant {
                value_type,
                variant,
                fields,
            } => (
                rebuilt(K::Variant {
                    value_type: *value_type,
                    variant: variant.clone(),
                    fields: fields
                        .iter()
                        .map(|(n, v)| (n.clone(), self.escaping(v)))
                        .collect(),
                }),
                Some(*value_type),
                false,
            ),
            K::Some { value_type, value } => (
                rebuilt(K::Some {
                    value_type: *value_type,
                    value: Box::new(self.escaping(value)),
                }),
                Some(*value_type),
                false,
            ),
            K::None { value_type } => (
                rebuilt(K::None {
                    value_type: *value_type,
                }),
                Some(*value_type),
                false,
            ),
            K::Closure {
                function,
                value_type,
                captures,
            } => (
                rebuilt(K::Closure {
                    function: function.clone(),
                    value_type: *value_type,
                    captures: captures.clone(),
                }),
                Some(*value_type),
                false,
            ),
            K::CallValue { callee, arguments } => {
                let (callee, cty, _) = self.expression(callee);
                let ret = cty.and_then(|ty| match ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => match self
                        .shape
                        .definition(id)
                    {
                        Some(TypeDefinition::Function { return_type, .. }) => Some(*return_type),
                        _ => None,
                    },
                    _ => None,
                });
                let arguments = arguments.iter().map(|a| self.expression(a).0).collect();
                (
                    rebuilt(K::CallValue {
                        callee: Box::new(callee),
                        arguments,
                    }),
                    ret,
                    false,
                )
            }
            K::Share { value, value_type } => (
                rebuilt(K::Share {
                    value: Box::new(self.escaping(value)),
                    value_type: *value_type,
                }),
                Some(*value_type),
                false,
            ),
            K::CloneRef { reference } => {
                let (r, ty, _) = self.expression(reference);
                (
                    rebuilt(K::CloneRef {
                        reference: Box::new(r),
                    }),
                    ty,
                    false,
                )
            }
            K::Downgrade {
                reference,
                value_type,
            } => (
                rebuilt(K::Downgrade {
                    reference: Box::new(self.expression(reference).0),
                    value_type: *value_type,
                }),
                Some(*value_type),
                false,
            ),
            K::Upgrade {
                reference,
                value_type,
            } => (
                rebuilt(K::Upgrade {
                    reference: Box::new(self.expression(reference).0),
                    value_type: *value_type,
                }),
                Some(*value_type),
                false,
            ),
            K::CellNew { value, value_type } => (
                rebuilt(K::CellNew {
                    value: Box::new(self.escaping(value)),
                    value_type: *value_type,
                }),
                Some(*value_type),
                false,
            ),
            K::CellGet { cell } => {
                let (c, cty, _) = self.expression(cell);
                let inner_ty = cty.and_then(|ty| {
                    let target = self.access_target(ty).unwrap_or(ty);
                    match target {
                        ValueType::Aggregate(id) | ValueType::Reference(id) => {
                            match self.shape.definition(id) {
                                Some(TypeDefinition::Cell { inner, .. }) => Some(*inner),
                                _ => None,
                            }
                        }
                        _ => None,
                    }
                });
                (rebuilt(K::CellGet { cell: Box::new(c) }), inner_ty, false)
            }
            K::CellSet { cell, value } => (
                rebuilt(K::CellSet {
                    cell: Box::new(self.expression(cell).0),
                    value: Box::new(self.escaping(value)),
                }),
                Some(ValueType::Unit),
                false,
            ),
            K::IsInstance { value, target } => (
                rebuilt(K::IsInstance {
                    value: Box::new(self.expression(value).0),
                    target: *target,
                }),
                Some(ValueType::Boolean),
                false,
            ),
            K::Downcast {
                value,
                target,
                result_type,
            } => (
                rebuilt(K::Downcast {
                    value: Box::new(self.expression(value).0),
                    target: *target,
                    result_type: *result_type,
                }),
                Some(*result_type),
                false,
            ),
            K::Await { future } => {
                let (f, fty, _) = self.expression(future);
                let out_ty = fty.and_then(|ty| match ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.shape.definition(id) {
                            Some(TypeDefinition::Future { output }) => Some(*output),
                            _ => None,
                        }
                    }
                    _ => None,
                });
                (
                    rebuilt(K::Await {
                        future: Box::new(f),
                    }),
                    out_ty,
                    false,
                )
            }
            K::Yield { value } => (
                rebuilt(K::Yield {
                    value: Box::new(self.expression(value).0),
                }),
                Some(ValueType::Unit),
                false,
            ),
            K::Spawn {
                callee,
                arguments,
                result_type,
            } => (
                rebuilt(K::Spawn {
                    callee: Box::new(self.expression(callee).0),
                    arguments: arguments.iter().map(|a| self.escaping(a)).collect(),
                    result_type: *result_type,
                }),
                Some(*result_type),
                false,
            ),
            K::Join { handle } => {
                let (h, hty, _) = self.expression(handle);
                let out_ty = hty.and_then(|ty| match ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.shape.definition(id) {
                            Some(TypeDefinition::ThreadHandle { result }) => Some(*result),
                            _ => None,
                        }
                    }
                    _ => None,
                });
                (
                    rebuilt(K::Join {
                        handle: Box::new(h),
                    }),
                    out_ty,
                    false,
                )
            }
            K::ChannelNew { value_type } => (
                rebuilt(K::ChannelNew {
                    value_type: *value_type,
                }),
                Some(*value_type),
                false,
            ),
            K::Send { channel, value } => (
                rebuilt(K::Send {
                    channel: Box::new(self.expression(channel).0),
                    value: Box::new(self.escaping(value)),
                }),
                Some(ValueType::Unit),
                false,
            ),
            K::Receive {
                channel,
                result_type,
            } => (
                rebuilt(K::Receive {
                    channel: Box::new(self.expression(channel).0),
                    result_type: *result_type,
                }),
                Some(*result_type),
                false,
            ),
            K::TypedTuple {
                value_type,
                elements,
            } => (
                rebuilt(K::TypedTuple {
                    value_type: *value_type,
                    elements: elements.iter().map(|v| self.escaping(v)).collect(),
                }),
                Some(*value_type),
                false,
            ),
            K::TypedMap {
                value_type,
                entries,
            } => (
                rebuilt(K::TypedMap {
                    value_type: *value_type,
                    entries: entries
                        .iter()
                        .map(|(k, v)| (self.escaping(k), self.escaping(v)))
                        .collect(),
                }),
                Some(*value_type),
                false,
            ),
            K::SetLiteral {
                value_type,
                elements,
            } => (
                rebuilt(K::SetLiteral {
                    value_type: *value_type,
                    elements: elements.iter().map(|v| self.escaping(v)).collect(),
                }),
                Some(*value_type),
                false,
            ),
            K::MapGet {
                map,
                key,
                result_type,
            } => (
                rebuilt(K::MapGet {
                    map: Box::new(self.expression(map).0),
                    key: Box::new(self.expression(key).0),
                    result_type: *result_type,
                }),
                Some(*result_type),
                false,
            ),
            K::MapContains { container, key } => (
                rebuilt(K::MapContains {
                    container: Box::new(self.expression(container).0),
                    key: Box::new(self.expression(key).0),
                }),
                Some(ValueType::Boolean),
                false,
            ),
            K::ContainerLen {
                container,
                value_type,
            } => (
                rebuilt(K::ContainerLen {
                    container: Box::new(self.expression(container).0),
                    value_type: *value_type,
                }),
                Some(*value_type),
                false,
            ),
            // A function's address: its place in the table, past where
            // the functions start.
            K::FunctionAddress { name: f } => match self.addresses.get(f) {
                Some(place) => {
                    self.addressed = true;
                    (int(FUNCTIONS + place), Some(ValueType::Pointer), false)
                }
                None => (
                    unsupported(
                        "the address of a function the program does not define",
                        span,
                    ),
                    Some(ValueType::Pointer),
                    false,
                ),
            },
            // A call through one: the function at its place in the table.
            K::CallAddress {
                address,
                arguments,
                return_type,
            } => {
                self.addressed = true;
                let address = self.expression(address).0;
                let place = Expression::new(
                    K::Binary {
                        op: BinaryOp::Subtract,
                        left: Box::new(address),
                        right: Box::new(int(FUNCTIONS)),
                    },
                    span,
                );
                let callee = Expression::new(
                    K::Index {
                        value: Box::new(name(TABLE, span)),
                        index: Box::new(place),
                    },
                    span,
                );
                let arguments = arguments
                    .iter()
                    .map(|a| Argument::Positional(self.expression(a).0))
                    .collect();
                (
                    rebuilt(K::Invoke {
                        callee: Box::new(callee),
                        arguments,
                    }),
                    Some(*return_type),
                    true,
                )
            }
            K::Function { .. } | K::Import { .. } | K::Bound { .. } => (e.clone(), None, false),
        }
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        l: Expression,
        a: Option<ValueType>,
        r: Expression,
        b: Option<ValueType>,
        span: Span,
    ) -> Lowered {
        use BinaryOp as B;
        let plain = binary(op, l.clone(), r.clone(), span);
        let comparison = matches!(
            op,
            B::Equal
                | B::NotEqual
                | B::Less
                | B::LessEqual
                | B::Greater
                | B::GreaterEqual
                | B::And
                | B::Or
        );
        if comparison {
            // An unsigned 128-bit value above the signed range is held as
            // its signed reading, which orders apart from it.
            let out = match (op, a) {
                (
                    B::Less | B::LessEqual | B::Greater | B::GreaterEqual,
                    Some(ValueType::Fixed {
                        bits: 128,
                        signedness: Signedness::Unsigned,
                    }),
                ) => binary(
                    op,
                    fixed(O::Compare, vec![l, r], 128, Signedness::Unsigned, span),
                    int(0),
                    span,
                ),
                _ => plain,
            };
            return (out, Some(ValueType::Boolean), false);
        }
        match (a, b) {
            (Some(ValueType::Pointer), Some(ValueType::Fixed { .. }))
            | (Some(ValueType::Fixed { .. }), Some(ValueType::Pointer)) => (
                wrap(plain, 64, Signedness::Unsigned, span),
                Some(ValueType::Pointer),
                false,
            ),
            (Some(ty @ ValueType::Fixed { bits, signedness }), _) => {
                // Computed on the operands' bits, as the result's may not
                // fit the evaluator's integers before it is cut to width.
                let operation = match op {
                    B::Add => Some(O::Add),
                    B::Subtract => Some(O::Subtract),
                    B::Multiply => Some(O::Multiply),
                    B::Divide => Some(O::Divide),
                    B::Remainder => Some(O::Remainder),
                    B::ShiftLeft => Some(O::ShiftLeft),
                    B::ShiftRight => Some(O::ShiftRight),
                    _ => None,
                };
                let out = match operation {
                    Some(operation) => fixed(operation, vec![l, r], bits, signedness, span),
                    None => wrap(plain, bits, signedness, span),
                };
                (out, Some(ty), false)
            }
            // Each result rounded to binary32, as the hardware's binary32
            // arithmetic gives it.
            (Some(ValueType::Float32), _) => (
                rebuilt_convert(ValueType::Float32, plain, span),
                Some(ValueType::Float32),
                false,
            ),
            (a, _) => (plain, a, false),
        }
    }

    /// A new block for a record or array of `ty`, zero but for `parts` (an
    /// offset, the type there, and the value).
    fn build(
        &self,
        ty: ValueType,
        parts: Vec<(u64, ValueType, Expression)>,
        span: Span,
    ) -> Expression {
        let (size, align) = self.layout(ty);
        let mut arguments = vec![int(size), int(align)];
        for (offset, part_ty, value) in parts {
            arguments.extend([int(offset), piece(self.piece(part_ty)), value]);
        }
        self.holding(call(O::Build, arguments, span), ty, span)
    }
}

/// Whether `body` has a `try` anywhere in it.
fn has_try(body: &[Statement]) -> bool {
    use Statement as S;
    let mut stack: Vec<&[Statement]> = vec![body];
    while let Some(stmts) = stack.pop() {
        for s in stmts {
            match s {
                S::Try { .. } | S::TypedTry { .. } | S::Raise { .. } | S::TypedRaise { .. } => {
                    return true;
                }
                S::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    stack.push(then_body);
                    stack.push(else_body);
                }
                S::While { body, .. } | S::ForEach { body, .. } | S::Defer { body } => {
                    stack.push(body);
                }
                S::Match { arms, .. } => {
                    for a in arms {
                        stack.push(&a.body);
                    }
                }
                S::Select { arms, default_body } => {
                    for a in arms {
                        stack.push(&a.body);
                    }
                    if let Some(d) = default_body {
                        stack.push(d);
                    }
                }
                _ => {}
            }
        }
    }
    false
}

/// The scalar variables whose address `body` takes (a place's root).
fn cells_of(body: &[Statement]) -> HashSet<String> {
    let mut found = HashSet::new();
    let mut walk = |e: &Expression| {
        visit_expression(e, &mut |e| {
            if let K::Address(place) | K::Borrow { place, .. } | K::Measure { place, .. } = &e.kind
            {
                found.insert(place.root.clone());
            }
        })
    };
    visit_statements(body, &mut walk);
    found
}

pub(crate) fn visit_statements(body: &[Statement], f: &mut dyn FnMut(&Expression)) {
    use Statement as S;
    let mut stack: Vec<&[Statement]> = vec![body];
    while let Some(stmts) = stack.pop() {
        for s in stmts {
            match s {
                S::Let { value, .. }
                | S::Assign { value, .. }
                | S::Return { value }
                | S::Evaluate { value } => f(value),
                S::Set { place, value, .. } => {
                    for step in &place.path {
                        if let Projection::Index(i) = step {
                            f(i);
                        }
                    }
                    f(value);
                }
                S::Store { address, value, .. } | S::VolatileStore { address, value, .. } => {
                    f(address);
                    f(value);
                }
                S::Push { list, value } | S::SetInsert { set: list, value } => {
                    f(list);
                    f(value);
                }
                S::MapInsert { map, key, value } => {
                    f(map);
                    f(key);
                    f(value);
                }
                S::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    f(condition);
                    stack.push(else_body);
                    stack.push(then_body);
                }
                S::While {
                    condition, body, ..
                } => {
                    f(condition);
                    stack.push(body);
                }
                S::ForEach { iterable, body, .. } => {
                    f(iterable);
                    stack.push(body);
                }
                S::Match { scrutinee, arms } => {
                    f(scrutinee);
                    for arm in arms {
                        if let Some(g) = &arm.guard {
                            f(g);
                        }
                        stack.push(&arm.body);
                    }
                }
                S::Defer { body } => stack.push(body),
                S::TypedTry {
                    body,
                    handlers,
                    finally_body,
                } => {
                    stack.push(finally_body);
                    for h in handlers {
                        stack.push(&h.body);
                    }
                    stack.push(body);
                }
                S::TypedRaise { value } => f(value),
                S::Select { arms, default_body } => {
                    if let Some(d) = default_body {
                        stack.push(d);
                    }
                    for arm in arms {
                        f(&arm.channel);
                        if let Some(v) = &arm.send_value {
                            f(v);
                        }
                        stack.push(&arm.body);
                    }
                }
                S::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    stack.push(finally_body);
                    stack.push(else_body);
                    for h in handlers {
                        stack.push(&h.body);
                    }
                    stack.push(body);
                }
                S::Print { values } => values.iter().for_each(&mut *f),
                S::Assert { condition } => f(condition),
                S::Raise { value: Some(v) } => f(v),
                S::Remove { container, key } | S::ContainerRemove { container, key } => {
                    f(container);
                    f(key);
                }
                S::Spread { from, .. } => f(from),
                _ => {}
            }
        }
    }
}

/// Calls `f` on `e` and every expression inside it.
pub(crate) fn visit_expression(e: &Expression, f: &mut dyn FnMut(&Expression)) {
    f(e);
    let mut each = |e: &Expression| visit_expression(e, f);
    match &e.kind {
        K::Binary { left, right, .. } | K::CheckedBinary { left, right, .. } => {
            each(left);
            each(right);
        }
        K::Unary { operand: value, .. }
        | K::CheckedUnary { operand: value, .. }
        | K::Convert { value, .. }
        | K::Field { value, .. }
        | K::Length { value, .. }
        | K::Load { address: value, .. }
        | K::VolatileLoad { address: value, .. }
        | K::Target { reference: value }
        | K::Own { value, .. }
        | K::Some { value, .. }
        | K::Share { value, .. }
        | K::CloneRef { reference: value }
        | K::Downgrade {
            reference: value, ..
        }
        | K::Upgrade {
            reference: value, ..
        }
        | K::CellNew { value, .. }
        | K::CellGet { cell: value }
        | K::IsInstance { value, .. }
        | K::Downcast { value, .. }
        | K::Await { future: value }
        | K::Yield { value }
        | K::Join { handle: value }
        | K::Receive { channel: value, .. }
        | K::ContainerLen {
            container: value, ..
        }
        | K::Assign { value, .. } => each(value),
        K::CellSet { cell: a, value: b }
        | K::Send {
            channel: a,
            value: b,
        }
        | K::MapGet { map: a, key: b, .. }
        | K::MapContains {
            container: a,
            key: b,
        } => {
            each(a);
            each(b);
        }
        K::Atomic {
            address,
            value,
            expected,
            ..
        } => {
            each(address);
            if let Some(v) = value {
                each(v);
            }
            if let Some(e) = expected {
                each(e);
            }
        }
        K::Repeat { value, count, .. } | K::Resize { value, count, .. } => {
            each(value);
            each(count);
        }
        K::Index { value, index } => {
            each(value);
            each(index);
        }
        K::Call { arguments, .. } => arguments.iter().for_each(each),
        K::CallValue { callee, arguments }
        | K::Spawn {
            callee, arguments, ..
        } => {
            each(callee);
            arguments.iter().for_each(each);
        }
        K::Record { fields, .. } | K::New { fields, .. } | K::Variant { fields, .. } => {
            fields.iter().for_each(|(_, v)| each(v))
        }
        K::Array { elements, .. } => elements.iter().for_each(|(_, v)| each(v)),
        K::Sequence { elements, .. }
        | K::Tuple { elements }
        | K::TypedTuple { elements, .. }
        | K::SetLiteral { elements, .. } => elements.iter().for_each(each),
        K::TypedMap { entries, .. } => entries.iter().for_each(|(k, v)| {
            each(k);
            each(v);
        }),
        K::Address(place)
        | K::Measure { place, .. }
        | K::Count { place, .. }
        | K::Duplicate { place, .. }
        | K::Move { place }
        | K::Borrow { place, .. } => {
            for step in &place.path {
                if let Projection::Index(i) = step {
                    each(i);
                }
            }
        }
        K::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            each(condition);
            each(then_value);
            each(else_value);
        }
        K::Map { entries } => entries.iter().for_each(|(k, v)| {
            each(k);
            each(v);
        }),
        K::Invoke { callee, arguments } => {
            each(callee);
            for a in arguments {
                match a {
                    Argument::Positional(v)
                    | Argument::Keyword(_, v)
                    | Argument::Spread(v)
                    | Argument::SpreadKeywords(v) => each(v),
                }
            }
        }
        K::CallAddress {
            address, arguments, ..
        } => {
            each(address);
            arguments.iter().for_each(each);
        }
        K::Slice {
            value,
            start,
            stop,
            step,
        } => {
            each(value);
            [start, stop, step]
                .into_iter()
                .flatten()
                .for_each(|p| each(p));
        }
        K::Namespace { body } => visit_statements(body, &mut each),
        K::Class { bases, members, .. } => {
            bases.iter().for_each(&mut each);
            each(members);
        }
        K::Literal(_)
        | K::Name(_)
        | K::Zero(_)
        | K::Text { .. }
        | K::Function { .. }
        | K::FunctionAddress { .. }
        | K::Import { .. }
        | K::Bound { .. }
        | K::None { .. }
        | K::Closure { .. }
        | K::ChannelNew { .. } => {}
    }
}

fn literal_type(literal: &Literal) -> Option<ValueType> {
    Some(match literal {
        Literal::Integer(_) => ValueType::Integer,
        Literal::Float(_) => ValueType::Float,
        Literal::Boolean(_) => ValueType::Boolean,
        Literal::String(_) => ValueType::String,
        Literal::Bytes(_) => ValueType::Bytes,
        Literal::Unit => ValueType::Unit,
        Literal::Fixed {
            bits, signedness, ..
        } => ValueType::Fixed {
            bits: *bits,
            signedness: *signedness,
        },
        Literal::Char(_) => ValueType::Char,
        Literal::Decimal {
            precision, scale, ..
        } => ValueType::Decimal {
            precision: *precision,
            scale: *scale,
        },
    })
}

fn call(operation: O, arguments: Vec<Expression>, span: Span) -> Expression {
    operation.call(arguments, span)
}

fn wrap(value: Expression, bits: u16, signedness: Signedness, span: Span) -> Expression {
    fixed(O::Wrap, vec![value], bits, signedness, span)
}

/// The `Fixed` operation `operation` on `operands` of a width and
/// signedness.
fn fixed(
    operation: O,
    mut operands: Vec<Expression>,
    bits: u16,
    signedness: Signedness,
    span: Span,
) -> Expression {
    operands.extend([
        int(u64::from(bits)),
        boolean(signedness == Signedness::Signed),
    ]);
    call(operation, operands, span)
}

/// The binding of the depth taken when the owner `n` was bound.
fn home(n: &str) -> String {
    format!("{n}$home")
}

/// Ends the frames from the depth `frame` holds, keeping the block `kept`
/// gives.
fn leave(frame: &str, kept: Option<Expression>, span: Span) -> Statement {
    Statement::Evaluate {
        value: call(
            O::Leave,
            vec![name(frame, span), kept.unwrap_or_else(|| int(0))],
            span,
        ),
    }
}

/// Whether `e` is an owner moved out for nothing, which ends its life.
fn is_release(e: &Expression) -> bool {
    matches!(&e.kind, K::Move { .. })
}

fn unsupported(what: &str, span: Span) -> Expression {
    call(O::Unsupported, vec![string(what)], span)
}

fn name(n: &str, span: Span) -> Expression {
    Expression::new(K::Name(n.to_string()), span)
}

fn int(n: u64) -> Expression {
    Expression::new(K::Literal(Literal::Integer(n.to_string())), Span::EMPTY)
}

/// An integer wider than an address.
fn wide(n: i128) -> Expression {
    Expression::new(K::Literal(Literal::Integer(n.to_string())), Span::EMPTY)
}

/// The argument naming the scalar a load, store or cell is of.
fn scalar(kind: Scalar) -> Expression {
    string(&kind.name())
}

/// The argument naming what a piece of a block holds.
fn piece(kind: Piece) -> Expression {
    string(&kind.name())
}

fn string(s: &str) -> Expression {
    Expression::new(K::Literal(Literal::String(s.to_string())), Span::EMPTY)
}

fn boolean(b: bool) -> Expression {
    Expression::new(K::Literal(Literal::Boolean(b)), Span::EMPTY)
}

fn binary(op: BinaryOp, left: Expression, right: Expression, span: Span) -> Expression {
    Expression::new(
        K::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    )
}

/// `value` converted to `to` where the program runs.
fn rebuilt_convert(to: ValueType, value: Expression, span: Span) -> Expression {
    Expression::new(
        K::Convert {
            to,
            value: Box::new(value),
        },
        span,
    )
}

fn add(address: Expression, offset: Expression, span: Span) -> Expression {
    binary(BinaryOp::Add, address, offset, span)
}

#[cfg(test)]
thread_local! {
    /// [`Lowering::kept`].
    static KEPT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// [`Lowering::walked`].
    static WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
