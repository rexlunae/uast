//! `Program::infer_references`: which pointers become references, and the
//! evidence each one that stays an address was missing.
use uast_core::{ByteOrder, Span};
use uast_semantic::*;

/// Makes the references of `program` that `claims` and its uses allow.
fn infer_with(program: &mut Program, claims: &Claims) -> Vec<Fallback> {
    program.claims = claims.clone();
    program.infer_references()
}

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn int(value: i64, bits: u16) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.to_string(),
        bits,
        signedness: Signedness::Signed,
    }))
}
fn name(n: &str) -> Expression {
    e(ExpressionKind::Name(n.into()))
}
fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    e(ExpressionKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}
fn add(left: Expression, right: Expression) -> Expression {
    binary(BinaryOp::Add, left, right)
}
fn null() -> Expression {
    e(ExpressionKind::Zero(ValueType::Pointer))
}
fn load(value_type: ValueType, address: Expression) -> Expression {
    e(ExpressionKind::Load {
        value_type,
        address: Box::new(address),
        order: match value_type {
            ValueType::Fixed { bits: 8, .. } => None,
            _ => Some(ByteOrder::Little),
        },
    })
}
fn store(address: Expression, value: Expression) -> Statement {
    Statement::Store {
        address,
        value,
        order: Some(ByteOrder::Little),
    }
}
fn call(function: &str, arguments: Vec<Expression>) -> Expression {
    e(ExpressionKind::Call {
        function: function.into(),
        arguments,
    })
}
fn evaluate(value: Expression) -> Statement {
    Statement::Evaluate { value }
}
fn bind(n: &str, ty: ValueType, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(ty),
        value,
        span: Span::EMPTY,
    }
}
fn address(root: &str) -> Expression {
    e(ExpressionKind::Address(Place {
        root: root.into(),
        path: vec![],
    }))
}
fn ret(value: Expression) -> Statement {
    Statement::Return { value }
}
fn function(
    n: &str,
    parameters: &[(&str, ValueType)],
    returns: ValueType,
    body: Vec<Statement>,
) -> Function {
    Function {
        name: n.into(),
        parameters: parameters
            .iter()
            .map(|(p, t)| Parameter::new(*p, *t, Span::EMPTY))
            .collect(),
        return_type: returns,
        body,
        span: Span::EMPTY,
    }
}

const U8: ValueType = ValueType::Fixed {
    bits: 8,
    signedness: Signedness::Unsigned,
};
const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const POINTER: ValueType = ValueType::Pointer;

/// A program of `functions`, where every pointer parameter is claimed to
/// point at an `i32` and the functions in `exported` may be called from
/// outside. It must check before and after.
fn infer(functions: Vec<Function>, exported: &[&str]) -> (Program, Vec<Fallback>) {
    let mut claims = Claims::default();
    for f in &functions {
        claims.targets.insert(
            f.name.clone(),
            f.parameters
                .iter()
                .map(|p| (p.value_type == POINTER).then_some(I32))
                .collect(),
        );
    }
    claims.exported = exported.iter().map(|n| n.to_string()).collect();
    let mut program = Program {
        functions,
        globals: vec![Global {
            name: "kept".into(),
            value_type: POINTER,
            value: null(),
            span: Span::EMPTY,
            constant: false,
        }],
        ..Program::default()
    };
    program.check().expect("checks before");
    let fallbacks = infer_with(&mut program, &claims);
    program.check().expect("checks after");
    (program, fallbacks)
}

/// What the parameter at `index` of `function` is: `(mutable, nullable)`
/// for a reference, `None` for an address.
fn reference(program: &Program, function: &str, index: usize) -> Option<(bool, bool)> {
    let f = program.functions.iter().find(|f| f.name == function)?;
    let ValueType::Reference(id) = f.parameters[index].value_type else {
        return None;
    };
    match program.definition(id)? {
        TypeDefinition::Access {
            hold: Hold::Borrowed { mutable },
            nullable,
            ..
        } => Some((*mutable, *nullable)),
        _ => None,
    }
}

fn reasons(fallbacks: &[Fallback], function: &str) -> Vec<FallbackReason> {
    fallbacks
        .iter()
        .filter(|f| f.function == function)
        .map(|f| f.reason)
        .collect()
}

/// `fn read(p) -> i32 { return *p }` and `fn write(p) { *p = 1 }`.
fn read() -> Function {
    function(
        "read",
        &[("p", POINTER)],
        I32,
        vec![ret(load(I32, name("p")))],
    )
}
fn write() -> Function {
    function(
        "write",
        &[("p", POINTER)],
        ValueType::Unit,
        vec![store(name("p"), int(1, 32))],
    )
}
/// `fn main() -> i32 { let x = 0; let px = &x; <body>; return 0 }`.
fn caller(body: Vec<Statement>) -> Function {
    let mut statements = vec![
        bind("x", I32, int(0, 32)),
        bind("px", POINTER, address("x")),
    ];
    statements.extend(body);
    statements.push(ret(int(0, 32)));
    function("main", &[], I32, statements)
}

#[test]
fn reads_and_writes_decide_whether_a_reference_writes() {
    let (program, fallbacks) = infer(
        vec![
            read(),
            write(),
            caller(vec![
                evaluate(call("write", vec![name("px")])),
                evaluate(call("read", vec![name("px")])),
            ]),
        ],
        &[],
    );
    assert_eq!(fallbacks, vec![]);
    assert_eq!(reference(&program, "read", 0), Some((false, false)));
    assert_eq!(reference(&program, "write", 0), Some((true, false)));
    // The variable is used in place: nothing holds its address.
    let main = &program.functions[2];
    assert!(
        !main
            .body
            .iter()
            .any(|s| matches!(s, Statement::Let { name, .. } if name == "px")),
        "{main:?}"
    );
}

/// A function other code may call takes a plain reference only when it
/// reads or writes through the pointer on every path first: then a call
/// with null had no meaning. Otherwise a caller may pass null.
#[test]
fn an_exported_function_takes_null_unless_it_always_dereferences() {
    let guarded = function(
        "guarded",
        &[("p", POINTER), ("flag", ValueType::Boolean)],
        ValueType::Unit,
        vec![Statement::If {
            condition: name("flag"),
            then_body: vec![store(name("p"), int(1, 32))],
            else_body: vec![],
        }],
    );
    // Hands its pointer to a function that always dereferences it.
    let forwards = function(
        "forwards",
        &[("p", POINTER)],
        ValueType::Unit,
        vec![evaluate(call("write", vec![name("p")]))],
    );
    // Calls a function that may not return before it dereferences.
    let late = function(
        "late",
        &[("p", POINTER)],
        ValueType::Unit,
        vec![evaluate(call("spin", vec![])), store(name("p"), int(1, 32))],
    );
    let spin = function(
        "spin",
        &[],
        ValueType::Unit,
        vec![Statement::While {
            condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
            body: vec![],
            label: None,
        }],
    );
    let (program, fallbacks) = infer(
        vec![read(), write(), guarded, forwards, late, spin],
        &["read", "write", "guarded", "forwards", "late"],
    );
    assert_eq!(fallbacks, vec![]);
    assert_eq!(reference(&program, "read", 0), Some((false, false)));
    assert_eq!(reference(&program, "write", 0), Some((true, false)));
    assert_eq!(reference(&program, "guarded", 0), Some((true, true)));
    assert_eq!(reference(&program, "forwards", 0), Some((true, false)));
    assert_eq!(reference(&program, "late", 0), Some((true, true)));
}

#[test]
fn a_pointer_that_is_kept_returned_or_computed_with_stays_an_address() {
    let keep = function(
        "keep",
        &[("p", POINTER)],
        ValueType::Unit,
        vec![Statement::Assign {
            name: "kept".into(),
            value: name("p"),
            span: Span::EMPTY,
        }],
    );
    let give = function("give", &[("p", POINTER)], POINTER, vec![ret(name("p"))]);
    let walk = function(
        "walk",
        &[("p", POINTER), ("n", I32)],
        I32,
        vec![
            Statement::Assign {
                name: "p".into(),
                value: add(name("p"), int(4, 64)),
                span: Span::EMPTY,
            },
            ret(load(I32, name("p"))),
        ],
    );
    let bytes = function(
        "bytes",
        &[("p", POINTER)],
        U8,
        vec![ret(load(U8, add(name("p"), int(1, 64))))],
    );
    let beyond = function(
        "beyond",
        &[("p", POINTER)],
        I32,
        vec![ret(load(I32, add(name("p"), int(4, 64))))],
    );
    let (program, fallbacks) = infer(vec![keep, give, walk, bytes, beyond], &[]);
    for (function, reason) in [
        ("keep", FallbackReason::Escapes),
        ("give", FallbackReason::Escapes),
        ("walk", FallbackReason::Assigned),
        ("bytes", FallbackReason::OutsideTarget),
    ] {
        assert_eq!(reasons(&fallbacks, function), vec![reason], "{function}");
        assert_eq!(reference(&program, function, 0), None, "{function}");
    }
    // Past its first value, it reaches the next of a run of them.
    assert_eq!(reasons(&fallbacks, "beyond"), vec![]);
    assert_eq!(run_of(&program, "beyond", 0), Some((I32, false)));
}

/// A reference needs every call of its function to be known and to pass
/// the address of a variable used for nothing else.
#[test]
fn callers_decide_too() {
    // The function's address is taken.
    let (program, fallbacks) = infer(
        vec![
            read(),
            caller(vec![bind(
                "f",
                POINTER,
                e(ExpressionKind::FunctionAddress {
                    name: "read".into(),
                }),
            )]),
        ],
        &[],
    );
    assert_eq!(
        reasons(&fallbacks, "read"),
        vec![FallbackReason::FunctionAddressed]
    );
    assert_eq!(reference(&program, "read", 0), None);

    // A caller passes an address it got from elsewhere.
    let (program, fallbacks) = infer(
        vec![
            read(),
            caller(vec![evaluate(call("read", vec![name("kept")]))]),
        ],
        &[],
    );
    assert_eq!(
        reasons(&fallbacks, "read"),
        vec![FallbackReason::CallerAddress]
    );
    assert_eq!(reference(&program, "read", 0), None);

    // A caller passes one variable twice.
    let both = function(
        "both",
        &[("a", POINTER), ("b", POINTER)],
        ValueType::Unit,
        vec![store(name("a"), int(1, 32)), store(name("b"), int(2, 32))],
    );
    let (program, fallbacks) = infer(
        vec![
            both,
            caller(vec![evaluate(call("both", vec![name("px"), name("px")]))]),
        ],
        &[],
    );
    assert_eq!(
        reasons(&fallbacks, "both"),
        vec![FallbackReason::Aliased, FallbackReason::Aliased]
    );
    assert_eq!(reference(&program, "both", 0), None);
    // The variable is still used in place: its address is lent to `both`
    // for the call, which does not keep it.
    assert_eq!(reasons(&fallbacks, "main"), vec![]);
}

/// A variable whose address is kept somewhere is not used in place, and
/// the functions it is passed to then take an address.
#[test]
fn a_variable_reached_some_other_way_stays_in_memory() {
    let keep = function(
        "keep",
        &[("p", POINTER)],
        ValueType::Unit,
        vec![Statement::Assign {
            name: "kept".into(),
            value: name("p"),
            span: Span::EMPTY,
        }],
    );
    let (program, fallbacks) = infer(
        vec![
            read(),
            keep,
            caller(vec![
                evaluate(call("keep", vec![name("px")])),
                evaluate(call("read", vec![name("px")])),
            ]),
        ],
        &[],
    );
    assert_eq!(reasons(&fallbacks, "main"), vec![FallbackReason::Escapes]);
    assert_eq!(
        reasons(&fallbacks, "read"),
        vec![FallbackReason::CallerAddress]
    );
    assert_eq!(reference(&program, "read", 0), None);
}

/// With no claim of what a pointer points at, nothing is inferred.
#[test]
fn a_pointer_with_no_stated_target_stays_an_address() {
    let mut program = Program {
        functions: vec![read()],
        ..Program::default()
    };
    let before = program.clone();
    let fallbacks = infer_with(&mut program, &Claims::default());
    assert_eq!(
        fallbacks,
        vec![Fallback {
            function: "read".into(),
            name: "p".into(),
            reason: FallbackReason::NoTarget,
        }]
    );
    assert_eq!(program, before);
    assert_eq!(
        fallbacks[0].to_string(),
        "`p` in `read` stays an address: what it points at is not stated"
    );
}

/// A function whose callers are not seen may be given one value through
/// two of its pointers. Two that only read may share it; a pair one of
/// which writes stays a pair of addresses. Where every caller is seen,
/// the callers decide.
#[test]
fn unseen_callers_may_pass_one_value_twice() {
    let both =
        |n: &str, body: Vec<Statement>| function(n, &[("a", POINTER), ("b", POINTER)], I32, body);
    let copy = || {
        both(
            "copy",
            vec![store(name("a"), load(I32, name("b"))), ret(int(0, 32))],
        )
    };
    let sum = || {
        both(
            "sum",
            vec![ret(add(load(I32, name("a")), load(I32, name("b"))))],
        )
    };
    let (program, fallbacks) = infer(vec![copy(), sum(), write()], &["copy", "sum", "write"]);
    assert_eq!(
        reasons(&fallbacks, "copy"),
        vec![FallbackReason::CallersMayAlias; 2]
    );
    assert_eq!(reference(&program, "copy", 0), None);
    assert_eq!(reference(&program, "copy", 1), None);
    // Read on every path, and neither written.
    assert_eq!(reference(&program, "sum", 0), Some((false, false)));
    assert_eq!(reference(&program, "sum", 1), Some((false, false)));
    // A sole pointer has nothing to share with.
    assert_eq!(reference(&program, "write", 0), Some((true, false)));

    // Not exported: its one caller passes two variables.
    let (program, fallbacks) = infer(
        vec![
            copy(),
            function(
                "main",
                &[],
                I32,
                vec![
                    bind("x", I32, int(0, 32)),
                    bind("y", I32, int(1, 32)),
                    bind("px", POINTER, address("x")),
                    bind("py", POINTER, address("y")),
                    ret(call("copy", vec![name("px"), name("py")])),
                ],
            ),
        ],
        &[],
    );
    assert_eq!(fallbacks, vec![]);
    assert_eq!(reference(&program, "copy", 0), Some((true, false)));
    assert_eq!(reference(&program, "copy", 1), Some((false, false)));
}

/// What a function whose callers are not seen reaches by an address it is
/// not given as a reference may be what one of its references reaches: a
/// pointer that stays an address beside it, or an address a global holds,
/// read by it or by a function it calls. Where either writes, the
/// reference stays an address; where both only read, it stands.
#[test]
fn what_else_an_unseen_caller_points_at_a_reference_reaches_is_weighed() {
    let twice = || ret(add(load(I32, name("b")), load(I32, name("b"))));
    // `a` reaches past its first value, a run no caller gives the count
    // of, so stays an address; it writes, or only reads.
    let second = || add(name("a"), int(4, 64));
    let beside = |n: &str, access: Statement| {
        function(
            n,
            &[("a", POINTER), ("b", POINTER)],
            I32,
            vec![access, twice()],
        )
    };
    // Through the address the global holds, here or in what it calls.
    let held = |n: &str, body: Vec<Statement>| {
        let mut body = body;
        body.push(ret(load(I32, name("b"))));
        function(n, &[("b", POINTER)], I32, body)
    };
    let poke = function(
        "poke",
        &[],
        ValueType::Unit,
        vec![store(name("kept"), int(1, 32))],
    );
    let (program, fallbacks) = infer(
        vec![
            beside("writes_beside", store(second(), int(1, 32))),
            beside("reads_beside", evaluate(load(I32, second()))),
            held("writes_held", vec![store(name("kept"), int(1, 32))]),
            held("reads_held", vec![evaluate(load(I32, name("kept")))]),
            held("calls_poke", vec![evaluate(call("poke", vec![]))]),
            poke,
        ],
        &[
            "writes_beside",
            "reads_beside",
            "writes_held",
            "reads_held",
            "calls_poke",
        ],
    );
    for (function, index) in [("writes_beside", 1), ("writes_held", 0), ("calls_poke", 0)] {
        assert_eq!(reference(&program, function, index), None, "{function}");
        assert!(
            fallbacks.iter().any(|f| f.function == function
                && f.name == "b"
                && f.reason == FallbackReason::CallersMayAlias),
            "{function}: {fallbacks:?}"
        );
    }
    assert_eq!(reference(&program, "reads_beside", 1), Some((false, false)));
    assert_eq!(reference(&program, "reads_held", 0), Some((false, false)));
}

/// The address one past the last element of an array is an address a
/// program may hold and compare, and reaches no element: it is not a
/// reference. The address of an element is.
#[test]
fn the_address_past_an_array_stays_an_address() {
    let cells = TypeDefinition::Array {
        element: I32,
        length: 4,
    };
    let at = |index: i64| {
        e(ExpressionKind::Address(Place {
            root: "xs".into(),
            path: vec![Projection::Index(int(index, 64))],
        }))
    };
    let run = |index: i64| {
        let mut program = Program {
            functions: vec![
                read(),
                function(
                    "main",
                    &[],
                    I32,
                    vec![
                        bind(
                            "xs",
                            ValueType::Aggregate(TypeId(0)),
                            e(ExpressionKind::Zero(ValueType::Aggregate(TypeId(0)))),
                        ),
                        bind("p", POINTER, at(index)),
                        ret(call("read", vec![name("p")])),
                    ],
                ),
            ],
            types: vec![cells.clone()],
            ..Program::default()
        };
        let mut claims = Claims::default();
        claims.targets.insert("read".into(), vec![Some(I32)]);
        program.check().expect("checks before");
        let fallbacks = infer_with(&mut program, &claims);
        program.check().expect("checks after");
        (program, fallbacks)
    };
    let (program, fallbacks) = run(3);
    assert_eq!(fallbacks, vec![]);
    assert_eq!(reference(&program, "read", 0), Some((false, false)));

    let (program, fallbacks) = run(4);
    assert_eq!(
        reasons(&fallbacks, "main"),
        vec![FallbackReason::OutsideTarget]
    );
    assert_eq!(
        reasons(&fallbacks, "read"),
        vec![FallbackReason::CallerAddress]
    );
    assert_eq!(reference(&program, "read", 0), None);
}

/// A name a function binds in a nested block, which a global has too,
/// stands for the global once the block is over: the two are not one
/// variable, so the local pointer is left an address and the read after
/// the block still goes through the global.
#[test]
fn a_local_that_shadows_a_global_is_not_taken_for_it() {
    let f = function(
        "f",
        &[("c", I32)],
        I32,
        vec![
            bind("x", I32, int(1, 32)),
            Statement::If {
                condition: binary(BinaryOp::NotEqual, name("c"), int(0, 32)),
                then_body: vec![
                    bind("kept", POINTER, address("x")),
                    store(name("kept"), int(5, 32)),
                ],
                else_body: vec![],
            },
            ret(load(I32, name("kept"))),
        ],
    );
    let (program, _) = infer(vec![f], &[]);
    let Some(Statement::Return { value }) = program.functions[0].body.last() else {
        panic!("`f` ends with a return");
    };
    assert!(
        matches!(&value.kind, ExpressionKind::Load { address, .. }
            if matches!(&address.kind, ExpressionKind::Name(n) if n == "kept")),
        "{value:?}"
    );
    let Statement::If { then_body, .. } = &program.functions[0].body[1] else {
        panic!("`f` tests `c`");
    };
    assert!(
        matches!(then_body[1], Statement::Store { .. }),
        "{then_body:?}"
    );
}

/// A scalar bound to an owner's name in a nested block is another
/// variable: using it after the owner moved is no use of the owner. The
/// value it is bound to is computed before it exists, and names the owner.
#[test]
fn a_scalar_that_shadows_a_moved_owner_is_not_the_owner() {
    let owned = ValueType::Reference(TypeId(0));
    let moved = || {
        evaluate(e(ExpressionKind::Move {
            place: Place {
                root: "p".into(),
                path: vec![],
            },
        }))
    };
    let program = |first: Expression| Program {
        functions: vec![function(
            "g",
            &[],
            I32,
            vec![
                bind(
                    "p",
                    owned,
                    e(ExpressionKind::Own {
                        value: Box::new(int(3, 32)),
                        value_type: owned,
                    }),
                ),
                moved(),
                Statement::If {
                    condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
                    then_body: vec![bind("p", I32, first), ret(name("p"))],
                    else_body: vec![],
                },
                ret(int(0, 32)),
            ],
        )],
        types: vec![TypeDefinition::Access {
            target: I32,
            hold: Hold::Owned,
            nullable: false,
        }],
        ..Program::default()
    };
    program(int(5, 32))
        .check()
        .expect("the scalar is not the owner");
    let reads_owner = e(ExpressionKind::Target {
        reference: Box::new(name("p")),
    });
    assert!(
        program(reads_owner).check().is_err(),
        "the value of the new binding reads the owner that was moved"
    );
}

/// A record `holder { inner: pointer }` whose field is declared to point
/// at an `i32`, in a function that gives the field memory for one, writes
/// it, and ends with `last`.
fn with_a_holder(last: Vec<Statement>) -> Program {
    let holder = ValueType::Aggregate(TypeId(0));
    let inner = || Place {
        root: "a".into(),
        path: vec![Projection::Field("inner".into())],
    };
    let held = || {
        e(ExpressionKind::Field {
            value: Box::new(name("a")),
            field: "inner".into(),
        })
    };
    let mut body = vec![
        bind("a", holder, e(ExpressionKind::Zero(holder))),
        Statement::Set {
            place: inner(),
            value: call(
                "obtain",
                vec![e(ExpressionKind::Literal(Literal::Fixed {
                    value: "4".into(),
                    bits: 64,
                    signedness: Signedness::Unsigned,
                }))],
            ),
            span: Span::EMPTY,
        },
        store(held(), int(7, 32)),
    ];
    body.extend(last);
    let mut claims = Claims::default();
    claims
        .fields
        .entry(TypeId(0))
        .or_default()
        .insert("inner".into(), I32);
    claims
        .roles
        .insert("obtain".into(), MemoryRole::Allocates { size: 0 });
    claims
        .roles
        .insert("dispose".into(), MemoryRole::Releases { pointer: 0 });
    let u64 = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let declared = |n: &str, parameter: ValueType, returns: ValueType| Declaration {
        name: n.into(),
        parameters: vec![Parameter::new("a", parameter, Span::EMPTY)],
        return_type: returns,
        span: Span::EMPTY,
        kind: DeclarationKind::Function,
    };
    Program {
        functions: vec![function("f", &[], I32, body)],
        types: vec![TypeDefinition::Record {
            name: "holder".into(),
            fields: vec![Field {
                name: "inner".into(),
                value_type: POINTER,
            }],
            overlapping: false,
            span: Span::EMPTY,
        }],
        declarations: vec![
            declared("obtain", u64, POINTER),
            declared("dispose", POINTER, ValueType::Unit),
        ],
        claims,
        ..Program::default()
    }
}

/// The type of `holder`'s field after the inference.
fn inner_type(program: &Program) -> ValueType {
    let TypeDefinition::Record { fields, .. } = &program.types[0] else {
        panic!("a record");
    };
    fields[0].value_type
}

/// A field that is given memory for one value, reached through, and
/// released owns what it holds; where the program copies its record whole
/// the copy would be a second holder, so the field stays an address, and
/// the fallback says why.
#[test]
fn a_field_owns_unless_its_record_is_copied() {
    let holder = ValueType::Aggregate(TypeId(0));
    let held = || {
        e(ExpressionKind::Field {
            value: Box::new(name("a")),
            field: "inner".into(),
        })
    };
    let finish = || {
        vec![
            bind("r", I32, load(I32, held())),
            evaluate(call("dispose", vec![held()])),
            ret(name("r")),
        ]
    };

    let mut program = with_a_holder(finish());
    program.check().expect("checks before");
    let fallbacks = program.infer_references();
    program.check().expect("checks after");
    assert_eq!(fallbacks, vec![]);
    let ValueType::Reference(id) = inner_type(&program) else {
        panic!("the field owns: {:?}", inner_type(&program));
    };
    assert_eq!(
        program.definition(id),
        Some(&TypeDefinition::Access {
            target: I32,
            hold: Hold::Owned,
            nullable: true,
        })
    );
    let body = &program.functions[0].body;
    assert!(
        matches!(&body[1], Statement::Set { value, .. } if matches!(value.kind, ExpressionKind::Own { .. })),
        "{:?}",
        body[1]
    );
    assert!(
        matches!(&body[4], Statement::Evaluate { value } if matches!(value.kind, ExpressionKind::Move { .. })),
        "{:?}",
        body[4]
    );

    // The record is copied whole before it is done with.
    let mut copying = vec![bind("b", holder, name("a"))];
    copying.extend(finish());
    let mut program = with_a_holder(copying);
    let before = program.clone();
    program.check().expect("checks before");
    let fallbacks = program.infer_references();
    program.check().expect("checks after");
    assert_eq!(inner_type(&program), POINTER);
    assert_eq!(program.functions, before.functions);
    assert_eq!(
        fallbacks,
        vec![Fallback {
            function: "holder".into(),
            name: "inner".into(),
            reason: FallbackReason::Copied,
        }]
    );

    // The pointer the field holds is read into a variable of its own.
    let mut aliasing = vec![bind("p", POINTER, held())];
    aliasing.extend(finish());
    let mut program = with_a_holder(aliasing);
    program.check().expect("checks before");
    let fallbacks = program.infer_references();
    program.check().expect("checks after");
    assert_eq!(inner_type(&program), POINTER);
    assert!(
        fallbacks.contains(&Fallback {
            function: "holder".into(),
            name: "inner".into(),
            reason: FallbackReason::Escapes,
        }),
        "{fallbacks:?}"
    );
}

/// An owner that may hold nothing, moved into a field that may hold
/// nothing, is moved as it is: the field owns, as it does where the owner
/// moved in always holds something.
#[test]
fn an_owner_that_may_hold_nothing_is_moved_into_a_field() {
    let four = || {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: "4".into(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))
    };
    let held = || {
        e(ExpressionKind::Field {
            value: Box::new(name("a")),
            field: "inner".into(),
        })
    };
    // Gives memory for one value, or nothing.
    let maybe = function(
        "maybe",
        &[("k", I32)],
        POINTER,
        vec![
            Statement::If {
                condition: binary(BinaryOp::Less, name("k"), int(0, 32)),
                then_body: vec![ret(null())],
                else_body: vec![],
            },
            bind("p", POINTER, call("obtain", vec![four()])),
            store(name("p"), name("k")),
            ret(name("p")),
        ],
    );
    let mut program = with_a_holder(vec![]);
    program.functions[0].body = vec![
        bind("a", ValueType::Aggregate(TypeId(0)), {
            e(ExpressionKind::Zero(ValueType::Aggregate(TypeId(0))))
        }),
        bind("q", POINTER, call("maybe", vec![int(7, 32)])),
        Statement::Set {
            place: Place {
                root: "a".into(),
                path: vec![Projection::Field("inner".into())],
            },
            value: name("q"),
            span: Span::EMPTY,
        },
        bind("r", I32, load(I32, held())),
        evaluate(call("dispose", vec![held()])),
        ret(name("r")),
    ];
    program.functions.push(maybe);
    program.claims.targets.insert("maybe".into(), vec![None]);
    for (function, local) in [("maybe", "p"), ("f", "q")] {
        program
            .claims
            .locals
            .entry(function.into())
            .or_default()
            .insert(local.into(), I32);
    }
    program.check().expect("checks before");
    let fallbacks = program.infer_references();
    program.check().expect("checks after");
    assert_eq!(fallbacks, vec![]);
    let owner = inner_type(&program);
    let ValueType::Reference(id) = owner else {
        panic!("the field owns: {owner:?}");
    };
    assert_eq!(
        program.definition(id),
        Some(&TypeDefinition::Access {
            target: I32,
            hold: Hold::Owned,
            nullable: true,
        })
    );
    let body = &program.functions[0].body;
    assert!(
        matches!(&body[1], Statement::Let { value_type, .. } if *value_type == Some(owner)),
        "{:?}",
        body[1]
    );
    assert!(
        matches!(&body[2], Statement::Set { value, .. } if matches!(value.kind, ExpressionKind::Move { .. })),
        "{:?}",
        body[2]
    );
}

/// What the parameter at `index` of `function` is when it is a reference
/// to a run: the element type, and whether it writes.
fn run_of(program: &Program, function: &str, index: usize) -> Option<(ValueType, bool)> {
    let f = program.functions.iter().find(|f| f.name == function)?;
    let ValueType::Reference(id) = f.parameters[index].value_type else {
        return None;
    };
    let TypeDefinition::Access {
        target: ValueType::Aggregate(run),
        hold: Hold::Borrowed { mutable },
        ..
    } = program.definition(id)?
    else {
        return None;
    };
    match program.definition(*run)? {
        TypeDefinition::Run { element, .. } => Some((*element, *mutable)),
        _ => None,
    }
}

/// A pointer loaded from at an index that is not a constant reaches a
/// run. Its callers decide whether it is a reference to one: each gives
/// it the start of an array, or one value that is no element of one. The
/// rules are those of the program, whatever language it was written in.
#[test]
fn an_indexed_pointer_is_a_reference_to_a_run() {
    let cells = ValueType::Aggregate(TypeId(0));
    let i64_ = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Signed,
    };
    // `fn nth(p, i) -> i32 { return p[i] }`, each step `scale` bytes.
    let nth = |scale: i64| {
        function(
            "nth",
            &[("p", POINTER), ("i", i64_)],
            I32,
            vec![ret(load(
                I32,
                add(
                    name("p"),
                    binary(BinaryOp::Multiply, name("i"), int(scale, 64)),
                ),
            ))],
        )
    };
    // `fn main() -> i32 { let xs = [0; 4]; let x = 0; let p = <given>;
    // return nth(p, 1) }`.
    let run = |nth: Function, given: Expression, exported: &[&str]| {
        let mut program = Program {
            functions: vec![
                nth,
                function(
                    "main",
                    &[],
                    I32,
                    vec![
                        bind("xs", cells, e(ExpressionKind::Zero(cells))),
                        bind("x", I32, int(0, 32)),
                        bind("p", POINTER, given),
                        ret(call("nth", vec![name("p"), int(1, 64)])),
                    ],
                ),
            ],
            types: vec![TypeDefinition::Array {
                element: I32,
                length: 4,
            }],
            ..Program::default()
        };
        program
            .claims
            .targets
            .insert("nth".into(), vec![Some(I32), None]);
        program.claims.exported = exported.iter().map(|n| n.to_string()).collect();
        program.check().expect("checks before");
        let fallbacks = program.infer_references();
        program.check().expect("checks after");
        (program, fallbacks)
    };
    let of = |path: Vec<Projection>| {
        e(ExpressionKind::Address(Place {
            root: "xs".into(),
            path,
        }))
    };
    let lent = |program: &Program| {
        let Some(Statement::Return { value }) = program.functions[1].body.last() else {
            panic!("a return");
        };
        let ExpressionKind::Call { arguments, .. } = &value.kind else {
            panic!("a call");
        };
        let ExpressionKind::Borrow { place, .. } = &arguments[0].kind else {
            panic!("a borrow: {:?}", arguments[0]);
        };
        place.clone()
    };
    let whole = Place {
        root: "xs".into(),
        path: vec![],
    };

    // The array, and the address of its first element: its elements.
    for given in [of(vec![]), of(vec![Projection::Index(int(0, 64))])] {
        let (program, fallbacks) = run(nth(4), given, &[]);
        assert_eq!(fallbacks, vec![]);
        assert_eq!(run_of(&program, "nth", 0), Some((I32, false)));
        assert_eq!(lent(&program), whole);
        // The load is a read of the element at the index.
        let Statement::Return { value } = &program.functions[0].body[0] else {
            panic!("a return");
        };
        assert!(
            matches!(&value.kind, ExpressionKind::Index { value, index }
                if matches!(value.kind, ExpressionKind::Target { .. })
                    && matches!(&index.kind, ExpressionKind::Name(n) if n == "i")),
            "{value:?}"
        );
    }

    // One value: a run of one.
    let (program, fallbacks) = run(nth(4), address("x"), &[]);
    assert_eq!(fallbacks, vec![]);
    assert_eq!(run_of(&program, "nth", 0), Some((I32, false)));
    assert_eq!(lent(&program).root, "x");

    // An element further in has elements before it, which a run starting
    // there would not have.
    let (program, fallbacks) = run(nth(4), of(vec![Projection::Index(int(1, 64))]), &[]);
    assert_eq!(
        reasons(&fallbacks, "nth"),
        vec![FallbackReason::CallerAddress]
    );
    assert_eq!(run_of(&program, "nth", 0), None);

    // A caller that is not seen gives an address with no count.
    let (program, fallbacks) = run(nth(4), of(vec![]), &["nth"]);
    assert_eq!(reasons(&fallbacks, "nth"), vec![FallbackReason::Uncounted]);
    assert_eq!(run_of(&program, "nth", 0), None);

    // Steps that are not the size of an element reach no element.
    let (program, fallbacks) = run(nth(2), of(vec![]), &[]);
    assert_eq!(
        reasons(&fallbacks, "nth"),
        vec![FallbackReason::OutsideTarget]
    );
    assert_eq!(run_of(&program, "nth", 0), None);

    // The address of an element, kept as an address.
    let keeping = function(
        "nth",
        &[("p", POINTER), ("i", i64_)],
        I32,
        vec![
            bind(
                "q",
                POINTER,
                add(name("p"), binary(BinaryOp::Multiply, name("i"), int(4, 64))),
            ),
            bind("r", POINTER, name("q")),
            ret(load(I32, name("r"))),
        ],
    );
    let (program, fallbacks) = run(keeping, of(vec![]), &[]);
    assert_eq!(reasons(&fallbacks, "nth"), vec![FallbackReason::Escapes]);
    assert_eq!(run_of(&program, "nth", 0), None);
}

/// Memory asked for by a count of bytes that is not one value's holds a
/// run of values: the variable bound to it owns the run, made with as
/// many elements as the bytes hold. The functions that allocate and
/// release are whichever the program's language has, by their roles.
#[test]
fn an_allocation_of_a_count_of_values_owns_a_run() {
    let u64_ = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let wide = |value: u64| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: value.to_string(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))
    };
    let second = || load(I32, add(name("v"), int(4, 64)));
    let inferred = |end: Vec<Statement>| {
        let mut body = vec![
            bind(
                "v",
                POINTER,
                call(
                    "obtain",
                    vec![binary(BinaryOp::Multiply, name("n"), wide(4))],
                ),
            ),
            store(
                add(name("v"), binary(BinaryOp::Multiply, name("i"), wide(4))),
                int(9, 32),
            ),
        ];
        body.extend(end);
        let declared = |n: &str, parameter: ValueType, returns: ValueType| Declaration {
            name: n.into(),
            parameters: vec![Parameter::new("a", parameter, Span::EMPTY)],
            return_type: returns,
            span: Span::EMPTY,
            kind: DeclarationKind::Function,
        };
        let mut program = Program {
            functions: vec![function("f", &[("n", u64_), ("i", u64_)], I32, body)],
            declarations: vec![
                declared("obtain", u64_, POINTER),
                declared("dispose", POINTER, ValueType::Unit),
            ],
            ..Program::default()
        };
        program
            .claims
            .locals
            .entry("f".into())
            .or_default()
            .insert("v".into(), I32);
        program
            .claims
            .roles
            .insert("obtain".into(), MemoryRole::Allocates { size: 0 });
        program
            .claims
            .roles
            .insert("dispose".into(), MemoryRole::Releases { pointer: 0 });
        program.check().expect("checks before");
        let fallbacks = program.infer_references();
        program.check().expect("checks after");
        (program, fallbacks)
    };

    let (program, fallbacks) = inferred(vec![
        bind("r", I32, second()),
        evaluate(call("dispose", vec![name("v")])),
        ret(name("r")),
    ]);
    assert_eq!(fallbacks, vec![]);
    let body = &program.functions[0].body;
    let Statement::Let {
        value_type: Some(ValueType::Reference(owner)),
        value,
        ..
    } = &body[0]
    else {
        panic!("an owner: {:?}", body[0]);
    };
    let Some(TypeDefinition::Access {
        target: ValueType::Aggregate(run),
        hold: Hold::Owned,
        nullable: false,
    }) = program.definition(*owner)
    else {
        panic!("an owner of a run: {:?}", program.definition(*owner));
    };
    assert_eq!(
        program.definition(*run),
        Some(&TypeDefinition::Run {
            element: I32,
            terminated: false,
            utf8: false,
        })
    );
    // As many as the bytes asked for hold: `(n * 4) / 4`.
    let ExpressionKind::Own { value: made, .. } = &value.kind else {
        panic!("a new value: {value:?}");
    };
    let ExpressionKind::Repeat {
        value: each, count, ..
    } = &made.kind
    else {
        panic!("a run: {made:?}");
    };
    assert_eq!(each.kind, ExpressionKind::Zero(I32));
    assert!(
        matches!(&count.kind, ExpressionKind::Binary { op: BinaryOp::Divide, left, right }
            if matches!(&left.kind, ExpressionKind::Convert { value, .. }
                if matches!(value.kind, ExpressionKind::Binary { op: BinaryOp::Multiply, .. }))
                && right.kind == wide(4).kind),
        "{count:?}"
    );
    // The store is a write of the element at the index, and the release
    // ends the owner.
    assert!(
        matches!(&body[1], Statement::Set { place, .. }
            if place.root == "v"
                && matches!(&place.path[..], [Projection::Target, Projection::Index(index)]
                    if matches!(&index.kind, ExpressionKind::Name(n) if n == "i"))),
        "{:?}",
        body[1]
    );
    assert!(
        matches!(&body[3], Statement::Evaluate { value } if matches!(value.kind, ExpressionKind::Move { .. })),
        "{:?}",
        body[3]
    );

    // Read after it is released: the release is not its last use.
    let (program, fallbacks) = inferred(vec![
        evaluate(call("dispose", vec![name("v")])),
        ret(second()),
    ]);
    assert_eq!(reasons(&fallbacks, "f"), vec![FallbackReason::Released]);
    assert_eq!(
        program.functions[0].body[0],
        bind(
            "v",
            POINTER,
            call(
                "obtain",
                vec![binary(BinaryOp::Multiply, name("n"), wide(4))],
            ),
        )
    );
}

/// An owner of a run assigned what the function that resizes gives for
/// its own memory holds the run still, with another count of elements:
/// the assignment is a resize of the run where it is. The function is
/// whichever the program's language has, by its role, and takes its
/// arguments in whatever order it does.
#[test]
fn a_resized_allocation_resizes_the_run_it_owns() {
    let u64_ = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let wide = |value: u64| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: value.to_string(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))
    };
    let assign = |n: &str, value: Expression| Statement::Assign {
        name: n.into(),
        value,
        span: Span::EMPTY,
    };
    let enlarged = || {
        assign(
            "v",
            call(
                "enlarge",
                vec![binary(BinaryOp::Multiply, name("m"), wide(4)), name("v")],
            ),
        )
    };
    let written = || {
        store(
            add(name("v"), binary(BinaryOp::Multiply, name("i"), wide(4))),
            int(9, 32),
        )
    };
    let ended = || {
        vec![
            bind("r", I32, load(I32, add(name("v"), int(4, 64)))),
            evaluate(call("dispose", vec![name("v")])),
            ret(name("r")),
        ]
    };
    let inferred = |bytes: Expression, rest: Vec<Statement>| {
        let mut body = vec![bind("v", POINTER, call("obtain", vec![bytes]))];
        body.extend(rest);
        let declared = |n: &str, parameters: &[ValueType], returns: ValueType| Declaration {
            name: n.into(),
            parameters: parameters
                .iter()
                .enumerate()
                .map(|(index, ty)| Parameter::new(format!("a{index}"), *ty, Span::EMPTY))
                .collect(),
            return_type: returns,
            span: Span::EMPTY,
            kind: DeclarationKind::Function,
        };
        let mut program = Program {
            functions: vec![function(
                "f",
                &[("n", u64_), ("m", u64_), ("i", u64_)],
                I32,
                body,
            )],
            declarations: vec![
                declared("obtain", &[u64_], POINTER),
                declared("enlarge", &[u64_, POINTER], POINTER),
                declared("dispose", &[POINTER], ValueType::Unit),
            ],
            ..Program::default()
        };
        program
            .claims
            .locals
            .entry("f".into())
            .or_default()
            .insert("v".into(), I32);
        for (function, role) in [
            ("obtain", MemoryRole::Allocates { size: 0 }),
            (
                "enlarge",
                MemoryRole::Resizes {
                    pointer: 1,
                    size: 0,
                },
            ),
            ("dispose", MemoryRole::Releases { pointer: 0 }),
        ] {
            program.claims.roles.insert(function.into(), role);
        }
        program.check().expect("checks before");
        let fallbacks = program.infer_references();
        program.check().expect("checks after");
        (program, fallbacks)
    };
    let several = || binary(BinaryOp::Multiply, name("n"), wide(4));

    let mut rest = vec![enlarged(), written()];
    rest.extend(ended());
    let (program, fallbacks) = inferred(several(), rest);
    assert_eq!(fallbacks, vec![]);
    let body = &program.functions[0].body;
    let Statement::Evaluate { value } = &body[1] else {
        panic!("a resize: {:?}", body[1]);
    };
    let ExpressionKind::Resize {
        place,
        count,
        value: each,
    } = &value.kind
    else {
        panic!("a resize: {value:?}");
    };
    assert_eq!((place.root.as_str(), place.path.len()), ("v", 0));
    assert_eq!(each.kind, ExpressionKind::Zero(I32));
    // As many as the bytes asked for hold: `(m * 4) / 4`.
    assert!(
        matches!(&count.kind, ExpressionKind::Binary { op: BinaryOp::Divide, left, right }
            if matches!(&left.kind, ExpressionKind::Convert { value, .. }
                if matches!(&value.kind, ExpressionKind::Binary { op: BinaryOp::Multiply, left, .. }
                    if matches!(&left.kind, ExpressionKind::Name(n) if n == "m")))
                && right.kind == wide(4).kind),
        "{count:?}"
    );
    assert!(
        matches!(&body[2], Statement::Set { place, .. } if place.root == "v"),
        "{:?}",
        body[2]
    );

    // Room for one value is an owner of one, which has no count to change.
    let mut rest = vec![enlarged()];
    rest.extend(ended());
    let (program, fallbacks) = inferred(wide(4), rest);
    assert_eq!(reasons(&fallbacks, "f"), vec![FallbackReason::Assigned]);
    assert_eq!(program.functions[0].body[1], enlarged());

    // Assigned anything else as well, it does not hold one run throughout.
    let mut rest = vec![
        enlarged(),
        assign("v", call("obtain", vec![wide(8)])),
        written(),
    ];
    rest.extend(ended());
    let (program, _) = inferred(several(), rest);
    assert_eq!(program.functions[0].body[1], enlarged());
    assert_eq!(program.functions[0].body[3], written());

    // Resized once it is released: the release is not its last use.
    let (_, fallbacks) = inferred(
        several(),
        vec![
            evaluate(call("dispose", vec![name("v")])),
            enlarged(),
            ret(int(0, 32)),
        ],
    );
    assert_eq!(reasons(&fallbacks, "f"), vec![FallbackReason::Released]);
}

/// Whether the parameter at `index` of `function` is a reference to a run
/// that ends at its first zero.
fn ends_at_zero(program: &Program, function: &str, index: usize) -> Option<bool> {
    let f = program.functions.iter().find(|f| f.name == function)?;
    let ValueType::Reference(id) = f.parameters[index].value_type else {
        return None;
    };
    let TypeDefinition::Access {
        target: ValueType::Aggregate(run),
        ..
    } = program.definition(id)?
    else {
        return None;
    };
    match program.definition(*run)? {
        TypeDefinition::Run { terminated, .. } => Some(*terminated),
        _ => None,
    }
}

/// A global the language lets no program write, of 8-bit elements with a
/// zero last, is constant text: given to a parameter that only reads, it
/// is written where it is used, and the parameter is a reference to a
/// run. The run ends at its first zero when every text it is given has
/// no zero inside. What measures to the first zero is whichever function
/// the frontend says does.
#[test]
fn constant_text_is_given_to_what_reads_it() {
    let i8_ = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Signed,
    };
    let u64_ = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let text = ValueType::Aggregate(TypeId(0));
    let inferred = |bytes: &[i64], more: Vec<Function>, last: Vec<Statement>| {
        let mut functions = vec![
            function(
                "size",
                &[("s", POINTER)],
                u64_,
                vec![ret(call("extent", vec![name("s")]))],
            ),
            function(
                "nth",
                &[("s", POINTER), ("i", u64_)],
                i8_,
                vec![ret(e(ExpressionKind::Load {
                    value_type: i8_,
                    address: Box::new(add(name("s"), name("i"))),
                    order: None,
                }))],
            ),
        ];
        functions.extend(more);
        let mut body = vec![bind(
            "r",
            u64_,
            add(
                call("size", vec![address("motto")]),
                call("extent", vec![address("motto")]),
            ),
        )];
        body.extend(last);
        body.push(ret(e(ExpressionKind::Convert {
            to: I32,
            value: Box::new(call("nth", vec![address("motto"), name("r")])),
        })));
        functions.push(function("main", &[], I32, body));
        let mut program = Program {
            functions,
            globals: vec![Global {
                name: "motto".into(),
                value_type: text,
                value: e(ExpressionKind::Array {
                    value_type: text,
                    elements: bytes
                        .iter()
                        .enumerate()
                        .filter(|(_, byte)| **byte != 0)
                        .map(|(at, byte)| (at as u64, int(*byte, 8)))
                        .collect(),
                }),
                span: Span::EMPTY,
                constant: false,
            }],
            declarations: vec![Declaration {
                name: "extent".into(),
                parameters: vec![Parameter::new("a", POINTER, Span::EMPTY)],
                return_type: u64_,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            }],
            types: vec![TypeDefinition::Array {
                element: i8_,
                length: bytes.len() as u64,
            }],
            ..Program::default()
        };
        for f in &program.functions {
            program.claims.targets.insert(
                f.name.clone(),
                f.parameters
                    .iter()
                    .map(|p| (p.value_type == POINTER).then_some(i8_))
                    .collect(),
            );
        }
        program.claims.constants.insert("motto".into());
        program
            .claims
            .roles
            .insert("extent".into(), MemoryRole::Measures { pointer: 0 });
        program.check().expect("checks before");
        let fallbacks = program.infer_references();
        program.check().expect("checks after");
        (program, fallbacks)
    };

    let (program, fallbacks) = inferred(&[97, 98, 99, 0], vec![], vec![]);
    assert_eq!(fallbacks, vec![]);
    assert_eq!(ends_at_zero(&program, "size", 0), Some(true));
    assert_eq!(ends_at_zero(&program, "nth", 0), Some(true));
    // The call that measured is a measure of what the reference reaches.
    assert!(
        matches!(&program.functions[0].body[0], Statement::Return { value }
            if matches!(&value.kind, ExpressionKind::Measure { place, .. }
                if place.root == "s" && place.path == [Projection::Target])),
        "{:?}",
        program.functions[0].body
    );
    // The text is written where it is given, its measure is a number,
    // and nothing is left of the global.
    let Statement::Let { value, .. } = &program.functions[2].body[0] else {
        panic!("a binding");
    };
    let ExpressionKind::Binary { left, right, .. } = &value.kind else {
        panic!("a sum: {value:?}");
    };
    assert!(
        matches!(&left.kind, ExpressionKind::Call { arguments, .. }
            if matches!(&arguments[0].kind, ExpressionKind::Text { bytes, .. } if bytes == b"abc")),
        "{left:?}"
    );
    assert!(
        matches!(&right.kind, ExpressionKind::Literal(Literal::Fixed { value, bits: 64, .. })
            if value == "3"),
        "{right:?}"
    );
    assert!(program.globals.is_empty());

    // A zero inside: all its bytes are given, to a run that is not known
    // to end at its first zero, and it measures to that zero.
    let (program, fallbacks) = inferred(&[97, 0, 99, 0], vec![], vec![]);
    assert_eq!(fallbacks, vec![]);
    assert_eq!(ends_at_zero(&program, "size", 0), Some(false));
    let Statement::Let { value, .. } = &program.functions[2].body[0] else {
        panic!("a binding");
    };
    assert!(
        matches!(&value.kind, ExpressionKind::Binary { left, right, .. }
            if matches!(&left.kind, ExpressionKind::Call { arguments, .. }
                if matches!(&arguments[0].kind, ExpressionKind::Text { bytes, .. }
                    if bytes == b"a\0c"))
                && matches!(&right.kind, ExpressionKind::Literal(Literal::Fixed { value, .. })
                    if value == "1")),
        "{value:?}"
    );

    // What writes is not given text the program may not write.
    let (program, fallbacks) = inferred(
        &[97, 98, 99, 0],
        vec![function(
            "set",
            &[("s", POINTER)],
            ValueType::Unit,
            vec![Statement::Store {
                address: name("s"),
                value: int(0, 8),
                order: None,
            }],
        )],
        vec![evaluate(call("set", vec![address("motto")]))],
    );
    assert_eq!(
        reasons(&fallbacks, "set"),
        vec![FallbackReason::CallerAddress]
    );
    assert_eq!(program.globals.len(), 1);
    // The others read it still.
    assert_eq!(ends_at_zero(&program, "size", 0), Some(true));
}

fn is_utf8(program: &Program, function: &str, index: usize) -> Option<bool> {
    let f = program.functions.iter().find(|f| f.name == function)?;
    let ValueType::Reference(id) = f.parameters[index].value_type else {
        return None;
    };
    let TypeDefinition::Access {
        target: ValueType::Aggregate(run),
        ..
    } = program.definition(id)?
    else {
        return None;
    };
    match program.definition(*run)? {
        TypeDefinition::Run { utf8, .. } => Some(*utf8),
        _ => None,
    }
}

/// Text that ends at a zero is UTF-8 where it is asked to be, which it
/// is unless the program, the function or the parameter is stated to
/// hold bytes, and where every text given to it is well-formed. What
/// shares text with a parameter that holds bytes holds bytes too, and
/// says why.
#[test]
fn text_is_utf8_unless_it_is_stated_to_be_bytes() {
    let i8_ = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Signed,
    };
    let u64_ = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let text = ValueType::Aggregate(TypeId(0));
    let inferred = |bytes: &[i64], encodings: TextEncodings| {
        let functions = vec![
            function(
                "size",
                &[("s", POINTER)],
                u64_,
                vec![ret(call("extent", vec![name("s")]))],
            ),
            function(
                "nth",
                &[("s", POINTER), ("i", u64_)],
                i8_,
                vec![ret(e(ExpressionKind::Load {
                    value_type: i8_,
                    address: Box::new(add(name("s"), name("i"))),
                    order: None,
                }))],
            ),
            function(
                "outer",
                &[("s", POINTER)],
                u64_,
                vec![ret(call("size", vec![name("s")]))],
            ),
            function(
                "main",
                &[],
                I32,
                vec![
                    bind(
                        "r",
                        u64_,
                        add(
                            call("size", vec![address("motto")]),
                            call("outer", vec![address("motto")]),
                        ),
                    ),
                    ret(e(ExpressionKind::Convert {
                        to: I32,
                        value: Box::new(call("nth", vec![address("motto"), name("r")])),
                    })),
                ],
            ),
        ];
        let mut program = Program {
            functions,
            globals: vec![Global {
                name: "motto".into(),
                value_type: text,
                value: e(ExpressionKind::Array {
                    value_type: text,
                    elements: bytes
                        .iter()
                        .enumerate()
                        .filter(|(_, byte)| **byte != 0)
                        .map(|(at, byte)| (at as u64, int(*byte, 8)))
                        .collect(),
                }),
                span: Span::EMPTY,
                constant: false,
            }],
            declarations: vec![Declaration {
                name: "extent".into(),
                parameters: vec![Parameter::new("a", POINTER, Span::EMPTY)],
                return_type: u64_,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            }],
            types: vec![TypeDefinition::Array {
                element: i8_,
                length: bytes.len() as u64,
            }],
            ..Program::default()
        };
        for f in &program.functions {
            program.claims.targets.insert(
                f.name.clone(),
                f.parameters
                    .iter()
                    .map(|p| (p.value_type == POINTER).then_some(i8_))
                    .collect(),
            );
        }
        program.claims.constants.insert("motto".into());
        program
            .claims
            .roles
            .insert("extent".into(), MemoryRole::Measures { pointer: 0 });
        program.claims.text = encodings;
        program.check().expect("checks before");
        let fallbacks = program.infer_references();
        program.check().expect("checks after");
        let found = ["size", "nth", "outer"].map(|f| {
            assert_eq!(ends_at_zero(&program, f, 0), Some(true), "{f}");
            is_utf8(&program, f, 0).expect("a run")
        });
        (found, fallbacks)
    };
    // "h\u{e9}" in UTF-8.
    let well_formed = [104, 0xc3 - 256, 0xa9 - 256, 0];

    // Nothing stated: all of it is text.
    let (found, fallbacks) = inferred(&well_formed, TextEncodings::default());
    assert_eq!(found, [true, true, true]);
    assert_eq!(fallbacks, vec![]);

    // The program holds bytes: none of it is, and nothing fell back,
    // since nothing more was asked.
    let (found, fallbacks) = inferred(
        &well_formed,
        TextEncodings {
            program: TextEncoding::Bytes,
            ..TextEncodings::default()
        },
    );
    assert_eq!(found, [false, false, false]);
    assert_eq!(fallbacks, vec![]);

    // One function holds bytes, and shares its text with no other.
    let (found, fallbacks) = inferred(
        &well_formed,
        TextEncodings {
            functions: [("nth".to_string(), TextEncoding::Bytes)].into(),
            ..TextEncodings::default()
        },
    );
    assert_eq!(found, [true, false, true]);
    assert_eq!(fallbacks, vec![]);

    // One parameter is text in a program of bytes.
    let (found, fallbacks) = inferred(
        &well_formed,
        TextEncodings {
            program: TextEncoding::Bytes,
            parameters: [(
                "nth".to_string(),
                [("s".to_string(), TextEncoding::Utf8)].into(),
            )]
            .into(),
            ..TextEncodings::default()
        },
    );
    assert_eq!(found, [false, true, false]);
    assert_eq!(fallbacks, vec![]);

    // What hands its text on to a function that holds bytes holds bytes.
    let (found, fallbacks) = inferred(
        &well_formed,
        TextEncodings {
            functions: [("size".to_string(), TextEncoding::Bytes)].into(),
            ..TextEncodings::default()
        },
    );
    assert_eq!(found, [false, true, false]);
    assert_eq!(reasons(&fallbacks, "outer"), vec![FallbackReason::Encoding]);
    assert_eq!(fallbacks.len(), 1);
    // It is reported as what it stays: a reference, not an address.
    assert_eq!(
        fallbacks[0].to_string(),
        "`s` in `outer` stays a reference to bytes that end at a zero: \
         text it is given or gives on is not known to be UTF-8"
    );

    // Text that is not well-formed is bytes wherever it goes.
    let (found, fallbacks) = inferred(&[104, -1, 0], TextEncodings::default());
    assert_eq!(found, [false, false, false]);
    for f in ["size", "nth", "outer"] {
        assert_eq!(reasons(&fallbacks, f), vec![FallbackReason::Encoding]);
    }
    assert_eq!(fallbacks.len(), 3);
}

/// What a program with its references made that does not check gives
/// up is named, with why: the whole inference, an interface left written
/// out, or a field left an address where it would have owned what it
/// holds.
#[test]
fn what_a_failed_check_gives_up_is_named() {
    let text = |function: &str, name: &str, reason| {
        Fallback {
            function: function.into(),
            name: name.into(),
            reason,
        }
        .to_string()
    };
    assert_eq!(
        text("", "", FallbackReason::Unchecked),
        "nothing is changed: the program with references did not pass its check"
    );
    assert_eq!(
        text("", "Shape", FallbackReason::InterfaceUnchecked),
        "`Shape` stays written out as the functions that find a record by its number: \
         the program with the interface made did not pass its check"
    );
    assert_eq!(
        text("buf", "data", FallbackReason::OwnerUnchecked),
        "`data` in `buf` stays an address: the program with the field an owner did not \
         pass its check"
    );
}

/// [`Program::bind_addresses`] takes time near linear in the program:
/// the names no variable may have, those of the globals and of the
/// functions, are gathered once and not for each function. With 750
/// and with 3000 functions that each take an address where they use it,
/// binding four times as many takes less than eight times as long,
/// where gathering the names for each function would take sixteen; and
/// the name each address is bound to is still that of no function. Each
/// size is timed as the least of five runs, the two sizes in turn, as a
/// pause of the machine lengthens a run and never shortens one.
#[test]
fn binding_addresses_takes_time_near_linear_in_the_functions() {
    let program = |count: usize| {
        let mut functions = vec![
            function("use_it", &[("p", POINTER)], ValueType::Unit, vec![]),
            function("at__1", &[], ValueType::Unit, vec![]),
        ];
        for i in 0..count {
            functions.push(function(
                &format!("f{i}"),
                &[],
                ValueType::Unit,
                vec![
                    bind("x", I32, int(0, 32)),
                    evaluate(call("use_it", vec![address("x")])),
                ],
            ));
        }
        let program = Program {
            functions,
            ..Program::default()
        };
        program.check().expect("checks");
        program
    };
    let binding = |program: &Program| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        program.bind_addresses();
        let took = started.elapsed();
        program.check().expect("checks with the addresses bound");
        assert!(
            matches!(
                &program.functions[2].body[1],
                Statement::Let { name, .. } if name == "at__2"
            ),
            "{:?}",
            program.functions[2].body
        );
        took
    };
    let (few, many) = (program(750), program(3000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        least_few = least_few.min(binding(&few));
        least_many = least_many.min(binding(&many));
    }
    assert!(
        least_many < least_few * 8,
        "binding 3000 functions took {least_many:?}, 750 {least_few:?}"
    );
}

/// A record of many fields, each read and written at its offset through
/// a pointer to the record, is reached field by field in time near
/// linear in its fields: where each field lies is found in one walk of
/// the record's fields, kept for every part reached, and not walked to
/// from the first field for each, nor each field before it walked to
/// from the first again, and the checker finds each field by its name
/// in one reading of the record's fields, not in a reading for each.
/// With 500 and with 2000 fields, making the references of four times as
/// many takes less than eight times as long, where a walk from the first
/// field for each part reached would take sixteen, and one for each
/// field before it sixty-four. Each size is timed as the least of three
/// runs, the two sizes in turn.
#[test]
fn the_parts_of_a_record_of_many_fields_are_reached_in_time_near_linear_in_them() {
    let wide = ValueType::Aggregate(TypeId(0));
    let program = |count: usize| {
        let at = |i: usize| add(name("p"), int(4 * i as i64, 64));
        let mut fill = vec![];
        for i in 0..count {
            fill.push(store(
                at(i),
                add(load(I32, at(count - 1 - i)), int(i as i64, 32)),
            ));
        }
        let mut program = Program {
            types: vec![TypeDefinition::Record {
                name: "wide".into(),
                fields: (0..count)
                    .map(|i| Field {
                        name: format!("f{i}"),
                        value_type: I32,
                    })
                    .collect(),
                overlapping: false,
                span: Span::EMPTY,
            }],
            functions: vec![
                function("fill", &[("p", POINTER)], ValueType::Unit, fill),
                function(
                    "run",
                    &[],
                    ValueType::Unit,
                    vec![
                        bind("w", wide, e(ExpressionKind::Zero(wide))),
                        evaluate(call("fill", vec![address("w")])),
                    ],
                ),
            ],
            ..Program::default()
        };
        program
            .claims
            .targets
            .insert("fill".into(), vec![Some(wide)]);
        program.bind_addresses();
        program.check().expect("checks");
        program
    };
    let inferring = |program: &Program| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = program.infer_references();
        let took = started.elapsed();
        assert_eq!(fallbacks, vec![]);
        assert!(
            matches!(
                program.functions[0].parameters[0].value_type,
                ValueType::Reference(_)
            ),
            "{:?}",
            program.functions[0].parameters
        );
        program.check().expect("checks with references");
        took
    };
    let (few, many) = (program(500), program(2000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "2000 fields took {least_many:?}, 500 {least_few:?}"
    );
}

/// A parameter that reaches a run of records of many fields, each field
/// of one read and written at its offset, reaches each in time near
/// linear in the fields: the size of the record, which says which
/// element an offset is in, is found once for the record and kept, not
/// found by a walk of its fields for each part reached. With 1000 and
/// with 4000 fields, making the references of four times as many takes
/// less than eight times as long, where a walk for each part reached
/// would take sixteen. Each size is timed as the least of three runs,
/// the two sizes in turn.
#[test]
fn the_parts_of_a_run_of_records_of_many_fields_are_reached_in_time_near_linear_in_them() {
    let wide = ValueType::Aggregate(TypeId(0));
    let index = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Signed,
    };
    let program = |count: usize| {
        let at = |i: usize| add(name("p"), int(4 * i as i64, 64));
        let mut fill = vec![];
        for i in 0..count {
            fill.push(store(
                at(i),
                add(load(I32, at(count - 1 - i)), int(i as i64, 32)),
            ));
        }
        // An element at an index that is not a constant: `p` reaches a
        // run.
        fill.push(store(
            add(
                name("p"),
                binary(BinaryOp::Multiply, name("n"), int(4 * count as i64, 64)),
            ),
            int(0, 32),
        ));
        let mut program = Program {
            types: vec![TypeDefinition::Record {
                name: "wide".into(),
                fields: (0..count)
                    .map(|i| Field {
                        name: format!("f{i}"),
                        value_type: I32,
                    })
                    .collect(),
                overlapping: false,
                span: Span::EMPTY,
            }],
            functions: vec![
                function(
                    "fill",
                    &[("p", POINTER), ("n", index)],
                    ValueType::Unit,
                    fill,
                ),
                function(
                    "run",
                    &[],
                    ValueType::Unit,
                    vec![
                        bind("w", wide, e(ExpressionKind::Zero(wide))),
                        evaluate(call("fill", vec![address("w"), int(0, 64)])),
                    ],
                ),
            ],
            ..Program::default()
        };
        program
            .claims
            .targets
            .insert("fill".into(), vec![Some(wide), None]);
        program.bind_addresses();
        program.check().expect("checks");
        program
    };
    let inferring = |program: &Program| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = program.infer_references();
        let took = started.elapsed();
        assert_eq!(fallbacks, vec![]);
        assert_eq!(run_of(&program, "fill", 0), Some((wide, true)));
        program.check().expect("checks with references");
        took
    };
    let (few, many) = (program(1000), program(4000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "4000 fields took {least_many:?}, 1000 {least_few:?}"
    );
}

/// A record of many fields that hold addresses, each written at its
/// offset through a pointer to the record, and each set by its name in
/// a variable of the record, is reached field by field in time near
/// linear in its fields: the field a store or a set reaches is found in
/// an index of the record's fields by its name, made once, not by a scan
/// from the first field for each. With 1000 and with 4000 fields, making
/// the references of four times as many takes less than eight times as
/// long, where a scan for each would take sixteen. Each size is timed as
/// the least of three runs, the two sizes in turn.
#[test]
fn the_fields_of_a_record_of_many_addresses_are_found_in_time_near_linear_in_them() {
    let wide = ValueType::Aggregate(TypeId(0));
    let program = |count: usize| {
        let at = |i: usize| add(name("p"), int(8 * i as i64, 64));
        let mut fill = vec![];
        for i in 0..count {
            fill.push(store(at(i), load(POINTER, at(count - 1 - i))));
        }
        let mut clear = vec![bind("v", wide, e(ExpressionKind::Zero(wide)))];
        for i in 0..count {
            clear.push(Statement::Set {
                place: Place {
                    root: "v".into(),
                    path: vec![Projection::Field(format!("f{i}"))],
                },
                value: null(),
                span: Span::EMPTY,
            });
        }
        let mut program = Program {
            types: vec![TypeDefinition::Record {
                name: "wide".into(),
                fields: (0..count)
                    .map(|i| Field {
                        name: format!("f{i}"),
                        value_type: POINTER,
                    })
                    .collect(),
                overlapping: false,
                span: Span::EMPTY,
            }],
            functions: vec![
                function("fill", &[("p", POINTER)], ValueType::Unit, fill),
                function("clear", &[], ValueType::Unit, clear),
                function(
                    "run",
                    &[],
                    ValueType::Unit,
                    vec![
                        bind("w", wide, e(ExpressionKind::Zero(wide))),
                        evaluate(call("fill", vec![address("w")])),
                        evaluate(call("clear", vec![])),
                    ],
                ),
            ],
            ..Program::default()
        };
        program
            .claims
            .targets
            .insert("fill".into(), vec![Some(wide)]);
        program.bind_addresses();
        program.check().expect("checks");
        program
    };
    let inferring = |program: &Program| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = program.infer_references();
        let took = started.elapsed();
        assert_eq!(fallbacks, vec![]);
        assert!(
            matches!(
                program.functions[0].parameters[0].value_type,
                ValueType::Reference(_)
            ),
            "{:?}",
            program.functions[0].parameters
        );
        program.check().expect("checks with references");
        took
    };
    let (few, many) = (program(1000), program(4000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "4000 fields took {least_many:?}, 1000 {least_few:?}"
    );
}

/// A variable of a record of many fields, each lent as a reference by
/// its name and read through it, is reached field by field in time near
/// linear in its fields: the type of the part each borrow reaches, and
/// whether it is within the variable and of fields that do not overlap,
/// are found in an index of the record's fields by name, and whether
/// another reference to the variable fell in one set of those that
/// fell, not by a scan from the first field, or of every other, for
/// each. With 1000 and with 4000 fields, making the references of four
/// times as many takes less than eight times as long, where a scan for
/// each would take sixteen. Each size is timed as the least of three
/// runs, the two sizes in turn.
#[test]
fn the_fields_of_a_record_of_many_fields_lent_by_name_are_found_in_time_near_linear_in_them() {
    let wide = ValueType::Aggregate(TypeId(0));
    let program = |count: usize| {
        let mut body = vec![bind("w", wide, e(ExpressionKind::Zero(wide)))];
        for i in 0..count {
            body.push(bind(
                &format!("q{i}"),
                POINTER,
                e(ExpressionKind::Address(Place {
                    root: "w".into(),
                    path: vec![Projection::Field(format!("f{i}"))],
                })),
            ));
        }
        for i in 0..count {
            body.push(evaluate(load(I32, name(&format!("q{i}")))));
        }
        let mut program = Program {
            types: vec![TypeDefinition::Record {
                name: "wide".into(),
                fields: (0..count)
                    .map(|i| Field {
                        name: format!("f{i}"),
                        value_type: I32,
                    })
                    .collect(),
                overlapping: false,
                span: Span::EMPTY,
            }],
            functions: vec![function("run", &[], ValueType::Unit, body)],
            ..Program::default()
        };
        program.bind_addresses();
        program.check().expect("checks");
        program
    };
    let inferring = |program: &Program| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = program.infer_references();
        let took = started.elapsed();
        assert_eq!(fallbacks, vec![]);
        program.check().expect("checks with references");
        took
    };
    let (few, many) = (program(1000), program(4000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "4000 fields took {least_many:?}, 1000 {least_few:?}"
    );
}

/// A program of `count` functions, each storing through the pointer it
/// is given what a call of the function `one` gives, what a call of a
/// function the program declares and does not define gives, and what a
/// global holds; `one` is stated last.
fn storing_calls(count: usize) -> (Program, Claims) {
    let mut functions = vec![];
    let mut claims = Claims::default();
    for at in 0..count {
        let writer = format!("w{at}");
        functions.push(function(
            &writer,
            &[("p", POINTER)],
            ValueType::Unit,
            vec![
                store(name("p"), call("one", vec![])),
                store(name("p"), call("outside", vec![])),
                store(name("p"), name("level")),
                store(name("p"), call("one", vec![])),
                store(name("p"), call("outside", vec![])),
                store(name("p"), call("one", vec![])),
            ],
        ));
        claims.targets.insert(writer, vec![Some(I32)]);
    }
    functions.push(function("one", &[], I32, vec![ret(int(1, 32))]));
    let program = Program {
        functions,
        globals: vec![Global {
            name: "level".into(),
            value_type: I32,
            value: int(2, 32),
            span: Span::EMPTY,
            constant: false,
        }],
        declarations: vec![Declaration {
            name: "outside".into(),
            kind: DeclarationKind::Function,
            parameters: vec![],
            return_type: I32,
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    (program, claims)
}

/// The type of what a call gives and of what a global holds is found
/// by name from what is read of the program once, not by a walk of its
/// functions, declarations and globals for each: four times as many
/// functions that each store such values through a pointer take less
/// than eight times as long to infer, where they took more than ten.
/// Each size is timed as the least of three runs, the two in turn.
#[test]
fn values_stored_through_pointers_are_typed_in_time_near_linear_in_the_functions() {
    const COUNT: usize = 4000;
    let inferring = |(program, claims): &(Program, Claims)| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = infer_with(&mut program, claims);
        let took = started.elapsed();
        // Each value stored is found to be what the pointer reaches.
        assert_eq!(fallbacks, vec![]);
        assert_eq!(reference(&program, "w0", 0), Some((true, false)));
        took
    };
    let (few, many) = (storing_calls(COUNT / 4), storing_calls(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "inferring {COUNT} functions took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
}

/// A program of `count` functions that each give an owner of a number
/// they allocate, each called by a function of its own that binds what
/// it gives, reads it and releases it.
fn owners_given(count: usize) -> (Program, Claims) {
    let u64_ = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let mut functions = vec![];
    let mut claims = Claims::default();
    for at in 0..count {
        let maker = format!("make{at}");
        functions.push(function(
            &maker,
            &[],
            POINTER,
            vec![
                bind(
                    "p",
                    POINTER,
                    call(
                        "obtain",
                        vec![e(ExpressionKind::Literal(Literal::Fixed {
                            value: "4".into(),
                            bits: 64,
                            signedness: Signedness::Unsigned,
                        }))],
                    ),
                ),
                store(name("p"), int(at as i64, 32)),
                ret(name("p")),
            ],
        ));
        claims
            .locals
            .entry(maker.clone())
            .or_default()
            .insert("p".into(), I32);
        let user = format!("use{at}");
        functions.push(function(
            &user,
            &[],
            I32,
            vec![
                bind("q", POINTER, call(&maker, vec![])),
                bind("r", I32, load(I32, name("q"))),
                evaluate(call("dispose", vec![name("q")])),
                ret(name("r")),
            ],
        ));
        claims
            .locals
            .entry(user)
            .or_default()
            .insert("q".into(), I32);
    }
    claims
        .roles
        .insert("obtain".into(), MemoryRole::Allocates { size: 0 });
    claims
        .roles
        .insert("dispose".into(), MemoryRole::Releases { pointer: 0 });
    let declared = |n: &str, parameter: ValueType, returns: ValueType| Declaration {
        name: n.into(),
        parameters: vec![Parameter::new("a", parameter, Span::EMPTY)],
        return_type: returns,
        span: Span::EMPTY,
        kind: DeclarationKind::Function,
    };
    let program = Program {
        functions,
        declarations: vec![
            declared("obtain", u64_, POINTER),
            declared("dispose", POINTER, ValueType::Unit),
        ],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    (program, claims)
}

/// Which functions give an owner, and whether each gives a run, is
/// found from the functions by their places and from the calls and the
/// owners bound counted once for each name, not by a scan of the
/// functions, of every function's calls and of every owner for each
/// function that gives one, nor by a scan of the functions for each call
/// that binds what one gives: four times as many functions that give an
/// owner, each called once, take less than eight times as long to
/// infer, where they took more than eighteen. Each size is timed as the
/// least of three runs, the two in turn.
#[test]
fn owners_given_by_many_functions_are_found_in_time_near_linear_in_them() {
    const COUNT: usize = 4000;
    let inferring = |(program, claims): &(Program, Claims)| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = infer_with(&mut program, claims);
        let took = started.elapsed();
        assert_eq!(fallbacks, vec![]);
        let Some(Statement::Let {
            value_type: Some(ValueType::Reference(owner)),
            ..
        }) = program.functions[1].body.first()
        else {
            panic!("an owner: {:?}", program.functions[1].body);
        };
        assert!(matches!(
            program.definition(*owner),
            Some(TypeDefinition::Access {
                hold: Hold::Owned,
                ..
            })
        ));
        took
    };
    let (few, many) = (owners_given(COUNT / 4), owners_given(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "inferring {COUNT} givers took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
}

/// A record of `count` numbers, and a function that stores each number
/// of a value of it through the pointer it is given, four times.
fn fields_stored(count: usize) -> (Program, Claims) {
    let record = ValueType::Aggregate(TypeId(0));
    let mut body = vec![bind("v", record, e(ExpressionKind::Zero(record)))];
    for _ in 0..4 {
        for at in 0..count {
            body.push(store(
                name("p"),
                e(ExpressionKind::Field {
                    value: Box::new(name("v")),
                    field: format!("f{at}"),
                }),
            ));
        }
    }
    let program = Program {
        types: vec![TypeDefinition::Record {
            name: "r".into(),
            fields: (0..count)
                .map(|at| Field {
                    name: format!("f{at}"),
                    value_type: I32,
                })
                .collect(),
            overlapping: false,
            span: Span::EMPTY,
        }],
        functions: vec![function("w", &[("p", POINTER)], ValueType::Unit, body)],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    let mut claims = Claims::default();
    claims.targets.insert("w".into(), vec![Some(I32)]);
    (program, claims)
}

/// The type of a field of a record, read where a value is stored, is
/// found in an index of the record's fields by name made once, not by a
/// scan of its fields for each: four times as many fields, each stored
/// four times through a pointer, take less than eight times as long to
/// infer, where they took ten. Each size is timed as the least of three
/// runs, the two in turn.
#[test]
fn fields_stored_through_a_pointer_are_typed_in_time_near_linear_in_them() {
    const COUNT: usize = 4000;
    let inferring = |(program, claims): &(Program, Claims)| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = infer_with(&mut program, claims);
        let took = started.elapsed();
        assert_eq!(fallbacks, vec![]);
        assert_eq!(reference(&program, "w", 0), Some((true, false)));
        took
    };
    let (few, many) = (fields_stored(COUNT / 4), fields_stored(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "inferring {COUNT} fields took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
}

/// A function that measures `count` times the text it is given with a
/// function the program declares, among `count` other functions that
/// give nothing and `count` other declarations, each named as that
/// function is but for its last letters, as the functions of one library
/// often are.
fn measuring(count: usize) -> (Program, Claims) {
    let u64_ = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let i8_ = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Signed,
    };
    let mut claims = Claims::default();
    let mut functions: Vec<Function> = (0..count)
        .map(|at| {
            function(
                &format!("text_extent_{at:05}"),
                &[],
                ValueType::Unit,
                vec![],
            )
        })
        .collect();
    functions.push(function(
        "size",
        &[("s", POINTER)],
        u64_,
        (0..count)
            .map(|k| {
                bind(
                    &format!("m{k}"),
                    u64_,
                    call("text_extent_bytes", vec![name("s")]),
                )
            })
            .chain([ret(name("m0"))])
            .collect(),
    ));
    claims.targets.insert("size".into(), vec![Some(i8_)]);
    claims.roles.insert(
        "text_extent_bytes".into(),
        MemoryRole::Measures { pointer: 0 },
    );
    let program = Program {
        functions,
        declarations: (0..count)
            .map(|at| format!("text_extent_d{at:04}"))
            .chain(["text_extent_bytes".into()])
            .map(|n| Declaration {
                name: n,
                parameters: vec![Parameter::new("a", POINTER, Span::EMPTY)],
                return_type: u64_,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            })
            .collect(),
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    (program, claims)
}

/// Whether a call measures text, what the function it calls gives and
/// whether it is one the program defines, the parameters of a function
/// called, and whether a name a function binds is one outside it too,
/// are found in the names read of the program once, not by a scan of its
/// functions, declarations and globals for each call or each function:
/// a function that measures its text four times as often, among four
/// times as many functions and declarations, takes less than eight times
/// as long to infer, where it took eleven. Each size is timed as the
/// least of three runs, the two in turn.
#[test]
fn a_function_among_many_that_measures_its_text_often_is_inferred_in_time_near_linear_in_them() {
    const COUNT: usize = 4000;
    let inferring = |(program, claims): &(Program, Claims)| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = infer_with(&mut program, claims);
        let took = started.elapsed();
        assert_eq!(fallbacks, vec![]);
        assert_eq!(ends_at_zero(&program, "size", 0), Some(true));
        took
    };
    let (few, many) = (measuring(COUNT / 4), measuring(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "inferring {COUNT} functions took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
}

/// The holder of [`with_a_holder`], held `depth` records down in a global
/// of the first: what holds it lives for the whole run.
fn with_a_holder_in_a_global(depth: u32) -> Program {
    let mut program = with_a_holder(vec![
        bind(
            "r",
            I32,
            load(
                I32,
                e(ExpressionKind::Field {
                    value: Box::new(name("a")),
                    field: "inner".into(),
                }),
            ),
        ),
        evaluate(call(
            "dispose",
            vec![e(ExpressionKind::Field {
                value: Box::new(name("a")),
                field: "inner".into(),
            })],
        )),
        ret(name("r")),
    ]);
    for i in 0..depth {
        program.types.push(TypeDefinition::Record {
            name: format!("n{i}"),
            fields: vec![Field {
                name: "inner".into(),
                value_type: ValueType::Aggregate(TypeId(if i + 1 < depth { i + 2 } else { 0 })),
            }],
            overlapping: false,
            span: Span::EMPTY,
        });
    }
    let outer = ValueType::Aggregate(TypeId(1));
    program.globals.push(Global {
        name: "kept".into(),
        value_type: outer,
        value: e(ExpressionKind::Zero(outer)),
        span: Span::EMPTY,
        constant: false,
    });
    program
}

/// A field does not own what it holds where its record is held, however
/// deep, by a global, which lives for the whole run: two records down or
/// a hundred, where only sixty-four were looked at and the field owned.
#[test]
fn a_field_of_a_record_held_deep_in_a_global_does_not_own() {
    for depth in [2, 100] {
        let mut program = with_a_holder_in_a_global(depth);
        program
            .check()
            .unwrap_or_else(|e| panic!("{depth} checks: {e:?}"));
        let fallbacks = program.infer_references();
        program
            .check()
            .unwrap_or_else(|e| panic!("{depth} checks after: {e:?}"));
        assert_eq!(inner_type(&program), POINTER, "{depth}");
        assert_eq!(
            fallbacks,
            vec![Fallback {
                function: "holder".into(),
                name: "inner".into(),
                reason: FallbackReason::Copied,
            }],
            "{depth}"
        );
    }
}

/// A record of `count` fields, each claimed to own a number, beside
/// `count` globals and `count` functions called from outside the program,
/// none of which holds the record.
fn fields_claimed(count: usize) -> (Program, Claims) {
    let mut claims = Claims::default();
    let record = TypeId(0);
    for at in 0..count {
        claims
            .fields
            .entry(record)
            .or_default()
            .insert(format!("f{at}"), I32);
        claims.exported.insert(format!("outside{at}"));
    }
    let program = Program {
        types: vec![TypeDefinition::Record {
            name: "r".into(),
            fields: (0..count)
                .map(|at| Field {
                    name: format!("f{at}"),
                    value_type: POINTER,
                })
                .collect(),
            overlapping: false,
            span: Span::EMPTY,
        }],
        globals: (0..count)
            .map(|at| Global {
                name: format!("g{at}"),
                value_type: I32,
                value: int(at as i64, 32),
                span: Span::EMPTY,
                constant: false,
            })
            .collect(),
        functions: (0..count)
            .map(|at| {
                function(
                    &format!("outside{at}"),
                    &[("x", I32)],
                    I32,
                    vec![ret(name("x"))],
                )
            })
            .collect(),
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    (program, claims)
}

/// Whether each of many fields claimed to own what it holds may, as far
/// as its record goes, is found in time near linear in them, beside as
/// many globals and functions called from outside the program: what is
/// in the globals and in what those functions take is found once for all
/// the fields, where each field scanned every global, every function and
/// every type for its record. Four times as many take less than eight
/// times as long, where they took eighteen.
#[test]
fn many_fields_claimed_to_own_are_weighed_in_time_near_linear_in_them() {
    const COUNT: usize = 4000;
    let inferring = |(program, claims): &(Program, Claims)| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = infer_with(&mut program, claims);
        let took = started.elapsed();
        assert_eq!(fallbacks, vec![]);
        took
    };
    let (few, many) = (fields_claimed(COUNT / 4), fields_claimed(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "inferring {COUNT} claimed fields took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
}

/// A record of `count` fields, each claimed to own a number, and a
/// function that copies one whole `count` times.
fn fields_copied(count: usize) -> (Program, Claims) {
    let mut claims = Claims::default();
    let record = TypeId(0);
    for at in 0..count {
        claims
            .fields
            .entry(record)
            .or_default()
            .insert(format!("f{at}"), I32);
    }
    let whole = ValueType::Aggregate(record);
    let mut body: Vec<Statement> = (0..count)
        .map(|at| bind(&format!("v{at}"), whole, name("p")))
        .collect();
    body.push(ret(int(0, 32)));
    let program = Program {
        types: vec![TypeDefinition::Record {
            name: "r".into(),
            fields: (0..count)
                .map(|at| Field {
                    name: format!("f{at}"),
                    value_type: POINTER,
                })
                .collect(),
            overlapping: false,
            span: Span::EMPTY,
        }],
        functions: vec![function("copies", &[("p", whole)], I32, body)],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    (program, claims)
}

/// Many fields claimed to own what they hold, in a record copied whole
/// many times, fall in time near linear in them: the fields of a record
/// copied once fall once, where each copy scanned every field and gave
/// each again. Four times as many fields, copied four times as often,
/// take less than eight times as long, where they took twenty-two.
#[test]
fn many_fields_claimed_to_own_copied_often_are_weighed_in_time_near_linear_in_them() {
    const COUNT: usize = 2000;
    let inferring = |(program, claims): &(Program, Claims)| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        let fallbacks = infer_with(&mut program, claims);
        let took = started.elapsed();
        assert_eq!(fallbacks.len(), claims.fields[&TypeId(0)].len());
        assert!(
            fallbacks
                .iter()
                .all(|f| f.function == "r" && f.reason == FallbackReason::Copied),
            "{fallbacks:?}"
        );
        took
    };
    let (few, many) = (fields_copied(COUNT / 4), fields_copied(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(inferring(&few));
        least_many = least_many.min(inferring(&many));
    }
    assert!(
        least_many < least_few * 8,
        "inferring {COUNT} claimed fields copied {COUNT} times took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
}
