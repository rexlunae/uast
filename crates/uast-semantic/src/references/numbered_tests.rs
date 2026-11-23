//! [`Numbered`] on programs whose pointers are references already, each
//! with one way to reach a record's number that is not a statement
//! naming it.
use super::{Addressed, Declined, Dispatch, Numbered, NumberedBody};
use crate::{
    BinaryOp, Declaration, DeclarationKind, Expression, ExpressionKind as K, Fallback,
    FallbackReason, Field, Function, Global, Hold, Implementation, InterfaceMethod, Literal,
    Parameter, Place, Program, Projection, Signedness, Statement, Tagged, TypeDefinition, TypeId,
    ValueType,
};
use std::collections::BTreeSet;
use uast_core::Span;

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const U64: ValueType = ValueType::Fixed {
    bits: 64,
    signedness: Signedness::Unsigned,
};
const SHAPE: ValueType = ValueType::Aggregate(TypeId(0));
const SQUARE: ValueType = ValueType::Aggregate(TypeId(1));
/// `&dyn shape`.
const READS: ValueType = ValueType::Reference(TypeId(2));
const SQUARE_WRITES: ValueType = ValueType::Reference(TypeId(3));
const SQUARE_READS: ValueType = ValueType::Reference(TypeId(4));
const I32_WRITES: ValueType = ValueType::Reference(TypeId(5));
/// A record that holds a `&mut square`.
const HOLDER: ValueType = ValueType::Aggregate(TypeId(6));
/// A record that holds a `&mut i32`.
const CELL: ValueType = ValueType::Aggregate(TypeId(7));

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn fixed(value: i64, ty: ValueType) -> Expression {
    let ValueType::Fixed { bits, signedness } = ty else {
        unreachable!()
    };
    e(K::Literal(Literal::Fixed {
        value: value.to_string(),
        bits,
        signedness,
    }))
}
fn name(n: &str) -> Expression {
    e(K::Name(n.into()))
}
fn call(function: &str, arguments: Vec<Expression>) -> Expression {
    e(K::Call {
        function: function.into(),
        arguments,
    })
}
fn place(root: &str, path: Vec<Projection>) -> Place {
    Place {
        root: root.into(),
        path,
    }
}
fn field(f: &str) -> Projection {
    Projection::Field(f.into())
}
fn lend(root: &str, path: Vec<Projection>, value_type: ValueType) -> Expression {
    e(K::Borrow {
        place: place(root, path),
        value_type,
    })
}
fn address(root: &str, path: Vec<Projection>) -> Expression {
    e(K::Address(place(root, path)))
}
fn bind(n: &str, ty: ValueType, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(ty),
        value,
        span: Span::EMPTY,
    }
}
fn set(root: &str, path: Vec<Projection>, value: Expression) -> Statement {
    Statement::Set {
        place: place(root, path),
        value,
        span: Span::EMPTY,
    }
}
fn evaluate(value: Expression) -> Statement {
    Statement::Evaluate { value }
}
fn ret(value: Expression) -> Statement {
    Statement::Return { value }
}
fn store(address: Expression, value: Expression) -> Statement {
    Statement::Store {
        address,
        value,
        order: Some(uast_core::ByteOrder::Little),
    }
}
fn parameters(of: &[(&str, ValueType)]) -> Vec<Parameter> {
    of.iter()
        .map(|(p, t)| Parameter::new(*p, *t, Span::EMPTY))
        .collect()
}
fn function(
    n: &str,
    of: &[(&str, ValueType)],
    returns: ValueType,
    body: Vec<Statement>,
) -> Function {
    Function {
        name: n.into(),
        parameters: parameters(of),
        return_type: returns,
        body,
        span: Span::EMPTY,
    }
}
fn record(n: &str, fields: &[(&str, ValueType)], overlapping: bool) -> TypeDefinition {
    TypeDefinition::Record {
        name: n.into(),
        fields: fields
            .iter()
            .map(|(f, t)| Field {
                name: (*f).into(),
                value_type: *t,
            })
            .collect(),
        overlapping,
        span: Span::EMPTY,
    }
}
fn access(target: ValueType, mutable: bool) -> TypeDefinition {
    TypeDefinition::Access {
        target,
        hold: Hold::Borrowed { mutable },
        nullable: false,
    }
}
fn global(n: &str, ty: ValueType) -> Global {
    Global {
        name: n.into(),
        value_type: ty,
        value: e(K::Zero(ty)),
        span: Span::EMPTY,
        constant: false,
    }
}
fn declared(n: &str, of: &[(&str, ValueType)], kind: DeclarationKind) -> Declaration {
    Declaration {
        name: n.into(),
        parameters: parameters(of),
        return_type: ValueType::Unit,
        span: Span::EMPTY,
        kind,
    }
}
/// The field `f` of the square the reference `root` reaches.
fn reached(root: &str, f: &str) -> Expression {
    e(K::Field {
        value: Box::new(e(K::Target {
            reference: Box::new(name(root)),
        })),
        field: f.into(),
    })
}

/// A `square` that holds its number, 1, and implements `shape`. Its
/// constructor writes the number, then the side, and then lends the
/// value as the interface to read its area into `seen`, which `run`
/// gives. A global `keep` holds an address, and `smash` writes the
/// eight bytes before the address it is given.
fn shapes() -> Program {
    let mut program = Program {
        types: vec![
            TypeDefinition::Interface {
                name: "shape".into(),
                methods: vec![InterfaceMethod {
                    name: "area".into(),
                    function: "shape_area".into(),
                    parameters: parameters(&[("s", READS)]),
                    return_type: I32,
                }],
                span: Span::EMPTY,
            },
            record(
                "square",
                &[("tag__", U64), ("side", I32), ("seen", I32)],
                false,
            ),
            access(SHAPE, false),
            access(SQUARE, true),
            access(SQUARE, false),
            access(I32, true),
            record("holder", &[("s", SQUARE_WRITES)], false),
            record("cell", &[("at", I32_WRITES)], false),
        ],
        globals: vec![global("keep", ValueType::Pointer)],
        functions: vec![
            function(
                "square_area",
                &[("q", SQUARE_READS)],
                I32,
                vec![ret(e(K::Binary {
                    op: BinaryOp::Multiply,
                    left: Box::new(reached("q", "side")),
                    right: Box::new(reached("q", "side")),
                }))],
            ),
            function(
                "square_new",
                &[("this", SQUARE_WRITES), ("s", I32)],
                ValueType::Unit,
                vec![
                    set(
                        "this",
                        vec![Projection::Target, field("tag__")],
                        fixed(1, U64),
                    ),
                    set("this", vec![Projection::Target, field("side")], name("s")),
                    set(
                        "this",
                        vec![Projection::Target, field("seen")],
                        call("ask", vec![lend("this", vec![Projection::Target], READS)]),
                    ),
                ],
            ),
            function(
                "ask",
                &[("s", READS)],
                I32,
                vec![ret(call("shape_area", vec![name("s")]))],
            ),
            function(
                "smash",
                &[("p", ValueType::Pointer)],
                ValueType::Unit,
                vec![store(
                    e(K::Binary {
                        op: BinaryOp::Subtract,
                        left: Box::new(name("p")),
                        right: Box::new(fixed(8, U64)),
                    }),
                    fixed(0, U64),
                )],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("q", SQUARE, e(K::Zero(SQUARE))),
                    evaluate(call(
                        "square_new",
                        vec![lend("q", vec![], SQUARE_WRITES), fixed(3, I32)],
                    )),
                    ret(e(K::Field {
                        value: Box::new(name("q")),
                        field: "seen".into(),
                    })),
                ],
            ),
        ],
        implementations: vec![Implementation {
            interface: TypeId(0),
            of: TypeId(1),
            functions: vec!["square_area".into()],
        }],
        ..Program::default()
    };
    program.claims.tagged.insert(
        TypeId(1),
        Tagged {
            interface: TypeId(0),
            field: "tag__".into(),
            tag: 1,
        },
    );
    program
}

fn body<'a>(program: &'a mut Program, function: &str) -> &'a mut Vec<Statement> {
    &mut program
        .functions
        .iter_mut()
        .find(|f| f.name == function)
        .expect("the function")
        .body
}

/// What [`Numbered::shown`] gives of `program`, which checks, with its
/// interfaces: nothing, or each value that is not shown.
fn all_shown(program: &Program) -> Vec<Declined> {
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    let made = Dispatch::made(program, &program.claims, &[]);
    Declined::merged(Numbered::shown(program, &program.claims, made, &[], vec![]))
}

/// The first value of `program`, which checks, that [`Numbered::shown`]
/// does not show.
fn shown(program: &Program) -> Result<(), Fallback> {
    match all_shown(program).into_iter().next() {
        Some(first) => Err(first.fallback),
        None => Ok(()),
    }
}

/// A `holder` of a reference that writes to the variable `root`.
fn holding(root: &str) -> Expression {
    e(K::Record {
        value_type: HOLDER,
        fields: vec![("s".into(), lend(root, vec![], SQUARE_WRITES))],
    })
}

/// A `cell` of the reference `at`.
fn cell(at: Expression) -> Expression {
    e(K::Record {
        value_type: CELL,
        fields: vec![("at".into(), at)],
    })
}

/// What is given where the bytes of `name`, in `function`, are reached.
fn exposed(function: &str, name: &str) -> Result<(), Fallback> {
    Err(Fallback {
        function: function.into(),
        name: name.into(),
        reason: FallbackReason::Exposed,
    })
}

/// The constructor's own lending is shown, since it comes after the
/// number is written. What is not guarded is reached as before: the
/// address is taken of a variable that holds a number of its own and
/// of one that holds a reference to it, a reference to it is given to
/// a function the program declares, and the value is stored through an
/// address and loaded from it.
#[test]
fn a_constructor_that_writes_the_number_first_is_shown() {
    let mut program = shapes();
    assert_eq!(shown(&program), Ok(()));

    program.declarations.push(declared(
        "scan",
        &[("into", I32_WRITES)],
        DeclarationKind::Function,
    ));
    let run = body(&mut program, "run");
    run.insert(0, bind("pad", U64, fixed(0, U64)));
    run.insert(1, bind("n", I32, fixed(0, I32)));
    run.insert(2, evaluate(call("smash", vec![address("n", vec![])])));
    run.insert(
        3,
        evaluate(call("scan", vec![lend("n", vec![], I32_WRITES)])),
    );
    run.insert(4, store(name("keep"), name("n")));
    run.insert(5, bind("c", CELL, cell(lend("n", vec![], I32_WRITES))));
    run.insert(6, evaluate(call("smash", vec![address("c", vec![])])));
    run.insert(
        7,
        bind(
            "m",
            I32,
            e(K::Load {
                value_type: I32,
                address: Box::new(name("keep")),
                order: Some(uast_core::ByteOrder::Little),
            }),
        ),
    );
    assert_eq!(shown(&program), Ok(()));
}

/// An address reaches every byte of its block: where one is made of a
/// value that holds a number, or of a value that holds a reference to
/// one, a store through it may write the number, and no statement that
/// names the number says so.
#[test]
fn no_address_is_made_of_what_holds_a_number() {
    // Of the variable itself, kept where a function the constructor
    // calls finds it.
    let mut program = shapes();
    program.functions.push(function(
        "wipe",
        &[],
        ValueType::Unit,
        vec![evaluate(call(
            "smash",
            vec![e(K::Binary {
                op: BinaryOp::Add,
                left: Box::new(name("keep")),
                right: Box::new(fixed(8, U64)),
            })],
        ))],
    ));
    body(&mut program, "run").insert(1, set("keep", vec![], address("q", vec![])));
    body(&mut program, "square_new").insert(2, evaluate(call("wipe", vec![])));
    assert_eq!(shown(&program), exposed("run", "q"));

    // Of a part of it.
    let mut program = shapes();
    body(&mut program, "run").insert(
        1,
        evaluate(call("smash", vec![address("q", vec![field("side")])])),
    );
    assert_eq!(shown(&program), exposed("run", "q"));

    // Of a value that holds a reference to it, whose bytes are its
    // address.
    let mut program = shapes();
    let run = body(&mut program, "run");
    run.insert(1, bind("h", HOLDER, holding("q")));
    run.insert(2, evaluate(call("smash", vec![address("h", vec![])])));
    assert_eq!(shown(&program), exposed("run", "h"));
}

/// A reference to a part of a value that holds a number reaches into
/// that value's block: it is kept from what the program does not
/// define as a reference to the value is, and so is every reference of
/// its type, which may be that one.
#[test]
fn a_reference_to_a_part_of_what_holds_a_number_is_kept_as_one_to_it() {
    let lent = |program: &mut Program| {
        program.functions.push(function(
            "grow",
            &[("side", I32_WRITES)],
            ValueType::Unit,
            vec![set("side", vec![Projection::Target], fixed(4, I32))],
        ));
        body(program, "square_new").insert(
            2,
            evaluate(call(
                "grow",
                vec![lend(
                    "this",
                    vec![Projection::Target, field("side")],
                    I32_WRITES,
                )],
            )),
        );
    };
    // Lent to a function of the program, it is no address.
    let mut program = shapes();
    lent(&mut program);
    assert_eq!(shown(&program), Ok(()));

    // Held by a value whose address is taken.
    let mut program = shapes();
    lent(&mut program);
    let grow = body(&mut program, "grow");
    grow.insert(
        0,
        bind(
            "c",
            CELL,
            cell(lend("side", vec![Projection::Target], I32_WRITES)),
        ),
    );
    grow.insert(1, evaluate(call("smash", vec![address("c", vec![])])));
    assert_eq!(shown(&program), exposed("grow", "c"));

    // Given to a function the program declares, which takes a
    // reference of that type from wherever one is lent.
    let mut program = shapes();
    lent(&mut program);
    program.declarations.push(declared(
        "scan",
        &[("into", I32_WRITES)],
        DeclarationKind::Function,
    ));
    assert_eq!(shown(&program), exposed("", "scan"));
}

/// Nor is a reference to one turned into an address another way: in a
/// value stored through an address or loaded from one, given to what
/// the program does not define, or held in a record whose other fields
/// read its bytes.
#[test]
fn no_reference_to_what_holds_a_number_leaves_the_program_s_hands() {
    // Stored where an address reaches it.
    let mut program = shapes();
    let run = body(&mut program, "run");
    run.insert(1, bind("h", HOLDER, holding("q")));
    run.insert(2, store(name("keep"), name("h")));
    assert_eq!(shown(&program), exposed("run", "h"));

    // Loaded from where an address reaches.
    let mut program = shapes();
    body(&mut program, "run").insert(
        1,
        bind(
            "h",
            HOLDER,
            e(K::Load {
                value_type: HOLDER,
                address: Box::new(name("keep")),
                order: Some(uast_core::ByteOrder::Little),
            }),
        ),
    );
    assert_eq!(shown(&program), exposed("run", "keep"));

    // Given to a function the program declares, as one more argument.
    let mut program = shapes();
    program.declarations.push(declared(
        "printf",
        &[("format", ValueType::Pointer)],
        DeclarationKind::VariadicFunction,
    ));
    body(&mut program, "square_new").insert(
        2,
        evaluate(call(
            "printf",
            vec![name("keep"), lend("this", vec![Projection::Target], READS)],
        )),
    );
    assert_eq!(shown(&program), exposed("square_new", "this"));

    // Or as what the function is declared to take.
    let mut program = shapes();
    program.declarations.push(declared(
        "watch",
        &[("s", READS)],
        DeclarationKind::Function,
    ));
    assert_eq!(shown(&program), exposed("", "watch"));

    // Given to a function called by its address.
    let mut program = shapes();
    body(&mut program, "run").insert(
        2,
        evaluate(e(K::CallAddress {
            address: Box::new(name("keep")),
            arguments: vec![lend("q", vec![], SQUARE_READS)],
            return_type: ValueType::Unit,
        })),
    );
    assert_eq!(shown(&program), exposed("run", "q"));

    // In a record whose fields overlap.
    let mut program = shapes();
    program
        .types
        .push(record("either", &[("whole", SQUARE), ("word", U64)], true));
    assert_eq!(shown(&program), exposed("", "either"));
}

/// A function called from where the call is not seen is given what its
/// caller holds an address of: it takes no value that holds a number.
#[test]
fn no_unseen_caller_gives_what_holds_a_number() {
    let mut program = shapes();
    program.claims.exported.insert("square_new".into());
    assert_eq!(shown(&program), exposed("square_new", "this"));

    let mut program = shapes();
    body(&mut program, "run").insert(
        0,
        set(
            "keep",
            vec![],
            e(K::FunctionAddress {
                name: "square_new".into(),
            }),
        ),
    );
    assert_eq!(shown(&program), exposed("square_new", "this"));
}

/// What is found of a value is found for the interfaces of the records
/// whose numbers it holds or reaches, and for no other: the address of
/// a `label`, which implements `named`, says nothing of `shape`, and
/// the address of a record with a `square` and a `label` in it is
/// found for both.
#[test]
fn what_is_found_of_a_value_is_found_for_its_own_interfaces() {
    let mut program = shapes();
    let named = TypeId(program.types.len() as u32);
    let label = TypeId(named.0 + 1);
    let both = TypeId(named.0 + 2);
    let label_reads = ValueType::Reference(TypeId(named.0 + 3));
    let named_reads = ValueType::Reference(TypeId(named.0 + 4));
    program.types.extend([
        TypeDefinition::Interface {
            name: "named".into(),
            methods: vec![InterfaceMethod {
                name: "length".into(),
                function: "named_length".into(),
                parameters: parameters(&[("n", named_reads)]),
                return_type: I32,
            }],
            span: Span::EMPTY,
        },
        record("label", &[("tag__", U64), ("letters", I32)], false),
        record(
            "both",
            &[("q", SQUARE), ("l", ValueType::Aggregate(label))],
            false,
        ),
        access(ValueType::Aggregate(label), false),
        access(ValueType::Aggregate(named), false),
    ]);
    program.functions.push(function(
        "label_length",
        &[("l", label_reads)],
        I32,
        vec![ret(reached("l", "letters"))],
    ));
    program.implementations.push(Implementation {
        interface: named,
        of: label,
        functions: vec!["label_length".into()],
    });
    program.claims.tagged.insert(
        label,
        Tagged {
            interface: named,
            field: "tag__".into(),
            tag: 1,
        },
    );
    assert_eq!(all_shown(&program), vec![]);

    program.functions.push(function(
        "peek",
        &[],
        ValueType::Unit,
        vec![
            bind(
                "l",
                ValueType::Aggregate(label),
                e(K::Zero(ValueType::Aggregate(label))),
            ),
            evaluate(call("smash", vec![address("l", vec![])])),
        ],
    ));
    let found = all_shown(&program);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(Err(found[0].fallback.clone()), exposed("peek", "l"));
    assert_eq!(found[0].interfaces, BTreeSet::from([named]));

    body(&mut program, "peek").extend([
        bind(
            "b",
            ValueType::Aggregate(both),
            e(K::Zero(ValueType::Aggregate(both))),
        ),
        evaluate(call("smash", vec![address("b", vec![])])),
    ]);
    let found = all_shown(&program);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(Err(found[1].fallback.clone()), exposed("peek", "b"));
    assert_eq!(found[1].interfaces, BTreeSet::from([TypeId(0), named]));
}

/// What is written whole over a value that holds its number is not
/// shown to hold it: the zero of its record, or a copy of a global,
/// whose number no statement of the program writes. A value lent after
/// either is not shown to hold its number.
#[test]
fn a_value_written_whole_is_not_shown_to_hold_its_number() {
    let unnumbered = |function: &str, name: &str| {
        Err(Fallback {
            function: function.into(),
            name: name.into(),
            reason: FallbackReason::Unnumbered,
        })
    };
    // Its record's zero, written over it after its constructor ran.
    let mut program = shapes();
    let run = body(&mut program, "run");
    run.insert(
        2,
        Statement::Assign {
            name: "q".into(),
            value: e(K::Zero(SQUARE)),
            span: Span::EMPTY,
        },
    );
    run.insert(3, evaluate(call("ask", vec![lend("q", vec![], READS)])));
    let found = all_shown(&program);
    assert!(
        found
            .iter()
            .any(|d| d.fallback.function == "run" && d.fallback.name == "q"),
        "{found:?}"
    );

    // A copy of a global that holds another number.
    let mut program = shapes();
    let mut g = global("g", SQUARE);
    g.value = e(K::Record {
        value_type: SQUARE,
        fields: vec![
            ("tag__".into(), fixed(7, U64)),
            ("side".into(), fixed(5, I32)),
            ("seen".into(), fixed(0, I32)),
        ],
    });
    program.globals.push(g);
    *body(&mut program, "run") = vec![
        bind("q", SQUARE, name("g")),
        ret(call("ask", vec![lend("q", vec![], READS)])),
    ];
    assert_eq!(shown(&program), unnumbered("run", "q"));
}

/// Each value reported is named: a record written whole with another
/// number by its record, the value an exported function returns by the
/// function, the value a call through an address returns by the
/// address, and an argument that is no variable by the variable it
/// reaches, or else by what it calls.
#[test]
fn each_value_declined_is_named() {
    let named = |function: &str, name: &str, reason: FallbackReason| Fallback {
        function: function.into(),
        name: name.into(),
        reason,
    };
    let mut program = shapes();
    program.globals.push(global("g", SQUARE));
    program.claims.exported.insert("make".into());
    program.functions.extend([
        function("make", &[], SQUARE, vec![ret(e(K::Zero(SQUARE)))]),
        function(
            "look",
            &[("r", SQUARE_READS)],
            I32,
            vec![ret(call(
                "ask",
                vec![lend("r", vec![Projection::Target], READS)],
            ))],
        ),
        function(
            "pass",
            &[("r", SQUARE_READS)],
            SQUARE_READS,
            vec![ret(name("r"))],
        ),
        function(
            "get",
            &[],
            SQUARE_READS,
            vec![ret(lend("g", vec![], SQUARE_READS))],
        ),
    ]);
    body(&mut program, "run").splice(
        2..2,
        [
            bind(
                "w",
                SQUARE,
                e(K::Record {
                    value_type: SQUARE,
                    fields: vec![
                        ("tag__".into(), fixed(7, U64)),
                        ("side".into(), fixed(5, I32)),
                        ("seen".into(), fixed(0, I32)),
                    ],
                }),
            ),
            bind(
                "c",
                SQUARE,
                e(K::CallAddress {
                    address: Box::new(name("keep")),
                    arguments: vec![],
                    return_type: SQUARE,
                }),
            ),
            evaluate(call(
                "look",
                vec![call("pass", vec![lend("q", vec![], SQUARE_READS)])],
            )),
            evaluate(call("look", vec![call("get", vec![])])),
        ],
    );
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    let made = Dispatch::made(&program, &program.claims, &[]);
    let found: Vec<Fallback> = Dispatch::unheld(&program, &made.records)
        .into_iter()
        .chain(all_shown(&program))
        .map(|declined| declined.fallback)
        .collect();
    for expected in [
        named("run", "square", FallbackReason::Renumbered),
        named("make", "make", FallbackReason::Exposed),
        named("run", "keep", FallbackReason::Exposed),
        named("run", "q", FallbackReason::Unnumbered),
        named("run", "get", FallbackReason::Unnumbered),
    ] {
        assert!(found.contains(&expected), "{expected:?} in {found:?}");
    }
    assert!(found.iter().all(|f| !f.name.is_empty()), "{found:?}");
}

/// A value declined that names no variable and calls nothing, a record
/// written whole or an owner made of one, is named by where it goes: one
/// stored through an address by the address, and an argument by the
/// function it is passed to, one the program declares or one that needs
/// it to hold its number.
#[test]
fn a_declined_value_that_names_nothing_is_named_by_where_it_goes() {
    const OWN: ValueType = ValueType::Reference(TypeId(8));
    let named = |function: &str, name: &str, reason: FallbackReason| Fallback {
        function: function.into(),
        name: name.into(),
        reason,
    };
    let square = || {
        e(K::Record {
            value_type: SQUARE,
            fields: vec![
                ("tag__".into(), fixed(1, U64)),
                ("side".into(), fixed(3, I32)),
                ("seen".into(), fixed(0, I32)),
            ],
        })
    };
    let mut program = shapes();
    program.types.push(TypeDefinition::Access {
        target: SQUARE,
        hold: Hold::Owned,
        nullable: false,
    });
    program.declarations.push(declared(
        "sink",
        &[("s", SQUARE)],
        DeclarationKind::Function,
    ));
    program.functions.push(function(
        "consume",
        &[("p", OWN)],
        I32,
        vec![ret(call(
            "ask",
            vec![lend("p", vec![Projection::Target], READS)],
        ))],
    ));
    body(&mut program, "run").splice(
        2..2,
        [
            store(name("keep"), e(K::Zero(SQUARE))),
            evaluate(call("sink", vec![square()])),
            evaluate(call(
                "consume",
                vec![e(K::Own {
                    value: Box::new(square()),
                    value_type: OWN,
                })],
            )),
        ],
    );
    let found: Vec<Fallback> = all_shown(&program)
        .into_iter()
        .map(|declined| declined.fallback)
        .collect();
    for expected in [
        named("run", "keep", FallbackReason::Exposed),
        named("run", "sink", FallbackReason::Exposed),
        named("run", "consume", FallbackReason::Unnumbered),
    ] {
        assert!(found.contains(&expected), "{expected:?} in {found:?}");
    }
    assert!(found.iter().all(|f| !f.name.is_empty()), "{found:?}");
}

/// A value declined at the top level that names nothing, stored through
/// an address that names nothing either, is named by where it is, the
/// top level, which is no name a program gives anything
/// ([`NumberedBody::TOP_LEVEL`]): no report is named by nothing.
#[test]
fn a_value_at_the_top_level_that_names_nothing_is_named_by_it() {
    let mut program = shapes();
    program
        .body
        .push(store(e(K::Zero(ValueType::Pointer)), e(K::Zero(SQUARE))));
    let found: Vec<Fallback> = all_shown(&program)
        .into_iter()
        .map(|declined| declined.fallback)
        .collect();
    let expected = Fallback {
        function: String::new(),
        name: NumberedBody::TOP_LEVEL.into(),
        reason: FallbackReason::Exposed,
    };
    assert!(found.contains(&expected), "{expected:?} in {found:?}");
    assert!(found.iter().all(|f| !f.name.is_empty()), "{found:?}");
}

/// A function that holds what is not read here, a `try`, keeps the
/// program from checking, so that references are not inferred of it at
/// all and nothing is changed; where it is read, its report is named
/// by the construct.
#[test]
fn what_is_not_read_keeps_the_program_from_checking() {
    let mut program = shapes();
    program.functions.push(function(
        "noise",
        &[],
        ValueType::Unit,
        vec![Statement::Try {
            body: vec![],
            handlers: vec![],
            else_body: vec![],
            finally_body: vec![],
        }],
    ));
    assert!(program.check().is_err());
    let mut inferred = program.clone();
    assert_eq!(
        inferred.infer_references(),
        vec![Fallback {
            function: String::new(),
            name: String::new(),
            reason: FallbackReason::Unchecked,
        }]
    );
    assert_eq!(inferred, program);
    let made = Dispatch::made(&program, &program.claims, &[]);
    let found = Numbered::shown(&program, &program.claims, made, &[], vec![]);
    assert!(
        found
            .iter()
            .any(|d| d.fallback.function == "noise" && d.fallback.name == "try"),
        "{found:?}"
    );
}

/// What is needed of a parameter, and which parameters fill what they
/// reach, are found in time near linear in the program, whatever the
/// order of its functions: with a chain of functions that each pass
/// what they are given on to the next, the last lending it as the
/// interface, and one that each pass it on to the next, the last
/// writing its number, each function before the one it calls, finding
/// what is shown for chains four times as long takes less than eight
/// times as long, where a reading of the program for each step would
/// take sixteen. Each length is timed as the least of five runs, the
/// two lengths in turn, as a pause of the machine lengthens a run and
/// never shortens one.
#[test]
fn what_is_needed_and_what_fills_are_found_in_time_near_linear_in_the_functions() {
    let finding = |program: &Program| {
        let started = std::time::Instant::now();
        let found = all_shown(program);
        let took = started.elapsed();
        assert_eq!(found, vec![]);
        took
    };
    let (few, many) = (chains(250), chains(1000));
    for program in [&few, &many] {
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    }
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        least_few = least_few.min(finding(&few));
        least_many = least_many.min(finding(&many));
    }
    assert!(
        least_many < least_few * 8,
        "chains of 1000 took {least_many:?}, of 250 {least_few:?}"
    );
}

/// A function that lends a value to many functions whose needs grow,
/// some directly and some along a chain of others, is read once after
/// them all, as the functions are read callees first: what is shown for
/// a program four times as large takes less than eight times as long,
/// where a reading of the caller again for each callee whose needs grew
/// would take sixteen. Each size is timed as the least of five runs, the
/// two sizes in turn, as a pause of the machine lengthens a run and
/// never shortens one.
#[test]
fn a_function_that_calls_many_is_read_once_after_them() {
    let finding = |program: &Program| {
        let started = std::time::Instant::now();
        let found = all_shown(program);
        let took = started.elapsed();
        assert_eq!(found, vec![]);
        took
    };
    let (few, many) = (calling_many(250), calling_many(1000));
    for program in [&few, &many] {
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    }
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        least_few = least_few.min(finding(&few));
        least_many = least_many.min(finding(&many));
    }
    assert!(
        least_many < least_few * 8,
        "{least_many:?} for 1000 callees, {least_few:?} for 250"
    );
}

/// A method of an interface that many functions call, and that many
/// records implement, is one step of the order the functions are read
/// in, which each call of it and each function that is it for a record
/// reaches once: the steps are those, and one for each call of a
/// function, so many at each size, and with four times as many callers
/// and as many records less than eight times as many, where a step from
/// each caller to each function that is the method would make sixteen
/// times as many. Every function that is the method comes before each
/// function that calls it, and what is shown is found in less than eight
/// times as long. Each size is timed as the least of five runs, the two
/// sizes in turn.
#[test]
fn a_method_many_call_and_many_records_implement_is_one_step_of_the_order() {
    // The steps of the order, and the place each function has in it, by
    // its name.
    let order = |program: &Program| {
        let body = Function {
            name: String::new(),
            parameters: vec![],
            return_type: ValueType::Unit,
            body: program.body.clone(),
            span: Span::EMPTY,
        };
        let functions: Vec<&Function> = program.functions.iter().chain([&body]).collect();
        let (_, calls) = Numbered::calls(&functions);
        let methods = Numbered::methods(program);
        let graph = Numbered::call_graph(&functions, &calls, &methods);
        let rank = Numbered::callees_first(&graph, functions.len());
        let steps = graph.iter().map(Vec::len).sum::<usize>();
        let placed: std::collections::HashMap<String, usize> = functions
            .iter()
            .zip(rank)
            .map(|(function, at)| (function.name.clone(), at))
            .collect();
        (steps, placed)
    };
    let finding = |program: &Program| {
        let started = std::time::Instant::now();
        let found = all_shown(program);
        let took = started.elapsed();
        assert_eq!(found, vec![]);
        took
    };
    let (few, many) = (implemented_by_many(500), implemented_by_many(2000));
    let mut steps = vec![];
    for (program, count) in [(&few, 500), (&many, 2000)] {
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        let (found, placed) = order(program);
        // Each user's call of the method and `ask`'s, each function that
        // is the method, `square_area` and one for each record, and the
        // calls of functions: `run`'s of each user and of `square_new`,
        // and `square_new`'s of `ask`.
        assert_eq!(found, (count + 1) + (count + 1) + (count + 2), "{count}");
        let last_method = (0..count)
            .map(|i| placed[&format!("area{i}")])
            .chain([placed["square_area"]])
            .max();
        let first_caller = (0..count)
            .map(|i| placed[&format!("use{i}")])
            .chain([placed["ask"]])
            .min();
        assert!(last_method < first_caller, "{count}");
        steps.push(found);
    }
    assert!(
        steps[1] < steps[0] * 8,
        "{} steps for 2000 callers and records, {} for 500",
        steps[1],
        steps[0]
    );
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        least_few = least_few.min(finding(&few));
        least_many = least_many.min(finding(&many));
    }
    assert!(
        least_many < least_few * 8,
        "{least_many:?} for 2000 callers and records, {least_few:?} for 500"
    );
}

/// What [`Numbered::shown`] gives of `program`, which checks, where
/// `interface` is not made for `name`, a variable of `function`: the
/// interfaces not made with it, besides those of what is found.
fn left_with(program: &Program, function: &str, name: &str, interface: TypeId) -> Vec<Declined> {
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    let made = Dispatch::made(program, &program.claims, &[]);
    let declined = Numbered::declined(
        function,
        name,
        FallbackReason::Unnumbered,
        BTreeSet::from([interface]),
    );
    Declined::merged(Numbered::shown(
        program,
        &program.claims,
        made,
        &[],
        vec![declined],
    ))
    .into_iter()
    .filter(|d| d.fallback.reason == FallbackReason::InterfaceReached)
    .collect()
}

/// The interfaces `one` and `two`, implemented by the records `a` and
/// `b`, whose numbers `run` writes before it lends one of each to
/// `both`, which lends its `a` as `one` and gives whether either is
/// null, and `b` as `two`.
fn tested() -> Program {
    let one = ValueType::Aggregate(TypeId(0));
    let two = ValueType::Aggregate(TypeId(1));
    let (a, b) = (
        ValueType::Aggregate(TypeId(2)),
        ValueType::Aggregate(TypeId(3)),
    );
    let reads_one = ValueType::Reference(TypeId(4));
    let reads_two = ValueType::Reference(TypeId(5));
    let reads_a = ValueType::Reference(TypeId(6));
    let reads_b = ValueType::Reference(TypeId(7));
    let maybe_a = ValueType::Reference(TypeId(8));
    let maybe_b = ValueType::Reference(TypeId(9));
    let maybe = |target: ValueType| TypeDefinition::Access {
        target,
        hold: Hold::Borrowed { mutable: false },
        nullable: true,
    };
    let interface = |n: &str, method: &str, reads: ValueType| TypeDefinition::Interface {
        name: n.into(),
        methods: vec![InterfaceMethod {
            name: method.into(),
            function: format!("{n}_{method}"),
            parameters: parameters(&[("s", reads)]),
            return_type: I32,
        }],
        span: Span::EMPTY,
    };
    // Whether `value`, a reference that may be null, is not, as a
    // number.
    let not_null = |value: Expression, maybe: ValueType| {
        e(K::Convert {
            to: I32,
            value: Box::new(e(K::Binary {
                op: BinaryOp::NotEqual,
                left: Box::new(value),
                right: Box::new(e(K::Zero(maybe))),
            })),
        })
    };
    let mut program = Program {
        types: vec![
            interface("one", "f", reads_one),
            interface("two", "g", reads_two),
            record("a", &[("tag__", U64), ("n", I32)], false),
            record("b", &[("tag__", U64), ("k", I32)], false),
            access(one, false),
            access(two, false),
            access(a, false),
            access(b, false),
            maybe(a),
            maybe(b),
        ],
        functions: vec![
            function("a_f", &[("q", reads_a)], I32, vec![ret(reached("q", "n"))]),
            function("b_g", &[("q", reads_b)], I32, vec![ret(reached("q", "k"))]),
            function(
                "both",
                &[("x", reads_a), ("y", maybe_b)],
                I32,
                vec![
                    bind(
                        "r",
                        I32,
                        call(
                            "one_f",
                            vec![lend("x", vec![Projection::Target], reads_one)],
                        ),
                    ),
                    ret(e(K::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(name("r")),
                        right: Box::new(e(K::Binary {
                            op: BinaryOp::BitOr,
                            left: Box::new(not_null(
                                e(K::Convert {
                                    to: maybe_a,
                                    value: Box::new(name("x")),
                                }),
                                maybe_a,
                            )),
                            right: Box::new(not_null(name("y"), maybe_b)),
                        })),
                    })),
                ],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("a", a, e(K::Zero(a))),
                    set("a", vec![field("tag__")], fixed(1, U64)),
                    bind("b", b, e(K::Zero(b))),
                    set("b", vec![field("tag__")], fixed(2, U64)),
                    ret(e(K::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(call(
                            "both",
                            vec![
                                lend("a", vec![], reads_a),
                                e(K::Convert {
                                    to: maybe_b,
                                    value: Box::new(lend("b", vec![], reads_b)),
                                }),
                            ],
                        )),
                        right: Box::new(call("two_g", vec![lend("b", vec![], reads_two)])),
                    })),
                ],
            ),
        ],
        implementations: vec![
            Implementation {
                interface: TypeId(0),
                of: TypeId(2),
                functions: vec!["a_f".into()],
            },
            Implementation {
                interface: TypeId(1),
                of: TypeId(3),
                functions: vec!["b_g".into()],
            },
        ],
        ..Program::default()
    };
    for (record, interface, tag) in [(2, 0, 1), (3, 1, 2)] {
        program.claims.tagged.insert(
            TypeId(record),
            Tagged {
                interface: TypeId(interface),
                field: "tag__".into(),
                tag,
            },
        );
    }
    program
}

/// Where `one` is not made, its methods take an address, so `both`'s
/// `x`, which it lends as `one`, takes one. What `both` gives is a
/// number, made of null tests of `x` and of `y`, which no address is:
/// so `y` takes none, no address reaches `run`'s `b`, and `two` is
/// made. A number that both null tests and pointer arithmetic are
/// written in is followed only where it is the address.
#[test]
fn a_number_made_of_null_tests_is_no_address() {
    let program = tested();
    assert_eq!(all_shown(&program), vec![]);
    assert_eq!(left_with(&program, "run", "a", TypeId(0)), vec![]);
}

/// The interfaces `one`, `two`, `getter` and `three`, implemented by
/// the records `a`, `b`, `h` and `c`. `getter`'s method gives a
/// reference to an `a`, which `h`'s function for it gives of the `a` it
/// holds beside a `b`. `from` binds what the method gives and lends it
/// as `one`, which no statement shows to hold its number; `from2`
/// passes it to `look`, which `run` also lends the `a` of a `p`, which
/// holds a `c` beside it. `run` lends an `h` as `getter` to both, and
/// a `b` and a `c` of their own as `two` and `three`.
fn got() -> Program {
    let ty = |at: u32| ValueType::Aggregate(TypeId(at));
    let reads = |at: u32| ValueType::Reference(TypeId(at));
    let (a, b, h, c, p) = (ty(4), ty(5), ty(6), ty(7), ty(8));
    let (one, two, getter, three) = (reads(9), reads(10), reads(11), reads(12));
    let (reads_a, reads_b, reads_h, reads_c) = (reads(13), reads(14), reads(15), reads(16));
    let interface =
        |n: &str, method: &str, reads: ValueType, gives: ValueType| TypeDefinition::Interface {
            name: n.into(),
            methods: vec![InterfaceMethod {
                name: method.into(),
                function: format!("{n}_{method}"),
                parameters: parameters(&[("s", reads)]),
                return_type: gives,
            }],
            span: Span::EMPTY,
        };
    let mut program = Program {
        types: vec![
            interface("one", "f", one, I32),
            interface("two", "g", two, I32),
            interface("getter", "get", getter, reads_a),
            interface("three", "h", three, I32),
            record("a", &[("tag__", U64), ("n", I32)], false),
            record("b", &[("tag__", U64), ("k", I32)], false),
            record("h", &[("tag__", U64), ("a", a), ("b", b)], false),
            record("c", &[("tag__", U64), ("m", I32)], false),
            record("p", &[("a", a), ("c", c)], false),
            access(ty(0), false),
            access(ty(1), false),
            access(ty(2), false),
            access(ty(3), false),
            access(a, false),
            access(b, false),
            access(h, false),
            access(c, false),
        ],
        functions: vec![
            function("a_f", &[("q", reads_a)], I32, vec![ret(reached("q", "n"))]),
            function("b_g", &[("q", reads_b)], I32, vec![ret(reached("q", "k"))]),
            function("c_h", &[("q", reads_c)], I32, vec![ret(reached("q", "m"))]),
            function(
                "h_get",
                &[("q", reads_h)],
                reads_a,
                vec![ret(lend(
                    "q",
                    vec![Projection::Target, field("a")],
                    reads_a,
                ))],
            ),
            function(
                "from",
                &[("g", getter)],
                I32,
                vec![
                    bind("t", reads_a, call("getter_get", vec![name("g")])),
                    ret(call(
                        "one_f",
                        vec![lend("t", vec![Projection::Target], one)],
                    )),
                ],
            ),
            function(
                "from2",
                &[("g", getter)],
                I32,
                vec![ret(call("look", vec![call("getter_get", vec![name("g")])]))],
            ),
            function("look", &[("r", reads_a)], I32, vec![ret(reached("r", "n"))]),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("hh", h, e(K::Zero(h))),
                    set("hh", vec![field("tag__")], fixed(3, U64)),
                    bind("pp", p, e(K::Zero(p))),
                    bind("bb", b, e(K::Zero(b))),
                    set("bb", vec![field("tag__")], fixed(2, U64)),
                    bind("cc", c, e(K::Zero(c))),
                    set("cc", vec![field("tag__")], fixed(4, U64)),
                    ret([
                        call("from", vec![lend("hh", vec![], getter)]),
                        call("from2", vec![lend("hh", vec![], getter)]),
                        call("look", vec![lend("pp", vec![field("a")], reads_a)]),
                        call("two_g", vec![lend("bb", vec![], two)]),
                        call("three_h", vec![lend("cc", vec![], three)]),
                    ]
                    .into_iter()
                    .reduce(|left, right| {
                        e(K::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(left),
                            right: Box::new(right),
                        })
                    })
                    .expect("calls")),
                ],
            ),
        ],
        ..Program::default()
    };
    for (interface, record, function, tag) in [
        (0, 4, "a_f", 1),
        (1, 5, "b_g", 2),
        (2, 6, "h_get", 3),
        (3, 7, "c_h", 4),
    ] {
        program.implementations.push(Implementation {
            interface: TypeId(interface),
            of: TypeId(record),
            functions: vec![function.into()],
        });
        program.claims.tagged.insert(
            TypeId(record),
            Tagged {
                interface: TypeId(interface),
                field: "tag__".into(),
                tag,
            },
        );
    }
    program
}

/// `one` is not made, as `from`'s `t` is not shown to hold its number.
/// Where it is not made, its methods take an address, so the reference
/// `from` lends as it is one, and so is what `getter`'s
/// method gives, which it is bound to: what each function that is the
/// method for a record gives, `h_get`'s, whose `h` it is given takes
/// one, and so `getter` is not made, and the `h` `run` lends to
/// `from` has its bytes reached, with its `b`'s number, so neither is
/// `two`. What the method gives is an address wherever it is passed
/// on, too: `from2` passes it to `look`, which takes one, as does each
/// call of it, so `run`'s `p` has its bytes reached, with its `c`'s
/// number, and `three` is not made either.
#[test]
fn what_a_method_gives_is_an_address_where_a_function_that_is_it_gives_one() {
    let found = all_shown(&got());
    let named: Vec<(&str, FallbackReason)> = found
        .iter()
        .map(|d| (d.fallback.name.as_str(), d.fallback.reason))
        .collect();
    assert_eq!(
        named,
        [
            ("t", FallbackReason::Unnumbered),
            ("two", FallbackReason::InterfaceReached),
            ("getter", FallbackReason::InterfaceReached),
            ("three", FallbackReason::InterfaceReached),
        ],
        "{found:?}"
    );
}

/// `lend` lends the `a` it is given as `one` and passes its `n` to
/// `twice`, which takes a reference to an `i32`; `run` gives `twice` a
/// reference it binds to its own `a`'s `n`, and passes its `b`'s `k` to
/// `other` by a reference of the same type. Where `one` is not made,
/// its methods take an address, so `lend`'s `a` takes one, and so does
/// `twice`'s parameter, at each call: `run`'s reference among them,
/// which is what it is bound to, an `a`. So `two` is made, though a
/// reference of the type reaches a part of a `b`.
#[test]
fn a_reference_a_function_binds_reaches_what_it_is_bound_to_where_it_takes_an_address() {
    let (one, two) = (
        ValueType::Aggregate(TypeId(0)),
        ValueType::Aggregate(TypeId(1)),
    );
    let (a, b) = (
        ValueType::Aggregate(TypeId(2)),
        ValueType::Aggregate(TypeId(3)),
    );
    let (reads_one, reads_two) = (
        ValueType::Reference(TypeId(4)),
        ValueType::Reference(TypeId(5)),
    );
    let (reads_a, reads_b) = (
        ValueType::Reference(TypeId(6)),
        ValueType::Reference(TypeId(7)),
    );
    let reads_i32 = ValueType::Reference(TypeId(8));
    let interface = |n: &str, method: &str, reads: ValueType| TypeDefinition::Interface {
        name: n.into(),
        methods: vec![InterfaceMethod {
            name: method.into(),
            function: format!("{n}_{method}"),
            parameters: parameters(&[("s", reads)]),
            return_type: I32,
        }],
        span: Span::EMPTY,
    };
    let read = |n: &str| {
        e(K::Target {
            reference: Box::new(name(n)),
        })
    };
    let sum = |values: Vec<Expression>| {
        values
            .into_iter()
            .reduce(|left, right| {
                e(K::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(left),
                    right: Box::new(right),
                })
            })
            .expect("values")
    };
    let mut program = Program {
        types: vec![
            interface("one", "f", reads_one),
            interface("two", "g", reads_two),
            record("a", &[("tag__", U64), ("n", I32)], false),
            record("b", &[("tag__", U64), ("k", I32)], false),
            access(one, false),
            access(two, false),
            access(a, false),
            access(b, false),
            access(I32, false),
        ],
        functions: vec![
            function("a_f", &[("q", reads_a)], I32, vec![ret(reached("q", "n"))]),
            function("b_g", &[("q", reads_b)], I32, vec![ret(reached("q", "k"))]),
            function("twice", &[("v", reads_i32)], I32, vec![ret(read("v"))]),
            function("other", &[("v", reads_i32)], I32, vec![ret(read("v"))]),
            function(
                "lend",
                &[("x", reads_a)],
                I32,
                vec![ret(sum(vec![
                    call(
                        "one_f",
                        vec![lend("x", vec![Projection::Target], reads_one)],
                    ),
                    call(
                        "twice",
                        vec![lend("x", vec![Projection::Target, field("n")], reads_i32)],
                    ),
                ]))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("aa", a, e(K::Zero(a))),
                    set("aa", vec![field("tag__")], fixed(1, U64)),
                    bind("bb", b, e(K::Zero(b))),
                    set("bb", vec![field("tag__")], fixed(2, U64)),
                    bind("r", reads_i32, lend("aa", vec![field("n")], reads_i32)),
                    ret(sum(vec![
                        call("lend", vec![lend("aa", vec![], reads_a)]),
                        call("twice", vec![name("r")]),
                        call("other", vec![lend("bb", vec![field("k")], reads_i32)]),
                        call("two_g", vec![lend("bb", vec![], reads_two)]),
                    ])),
                ],
            ),
        ],
        implementations: vec![
            Implementation {
                interface: TypeId(0),
                of: TypeId(2),
                functions: vec!["a_f".into()],
            },
            Implementation {
                interface: TypeId(1),
                of: TypeId(3),
                functions: vec!["b_g".into()],
            },
        ],
        ..Program::default()
    };
    for (record, interface, tag) in [(2, 0, 1), (3, 1, 2)] {
        program.claims.tagged.insert(
            TypeId(record),
            Tagged {
                interface: TypeId(interface),
                field: "tag__".into(),
                tag,
            },
        );
    }
    assert_eq!(all_shown(&program), vec![]);
    assert_eq!(left_with(&program, "run", "aa", TypeId(0)), vec![]);
}

/// A function that is given an `a`, which holds a `b`, by value, and
/// lends it as `one`, which `a` implements: no statement shows what it
/// is given to hold its number, so `one` is not made. Where it is not
/// made, its methods take an address, so the function's own `a` is
/// passed as one, and its bytes are reached, with the number of the `b`
/// it holds: `two`, which `b` implements, is not made either.
#[test]
fn what_a_function_is_given_by_value_has_its_bytes_reached_where_it_is_lent() {
    let (one, two) = (
        ValueType::Aggregate(TypeId(0)),
        ValueType::Aggregate(TypeId(1)),
    );
    let (b, a) = (
        ValueType::Aggregate(TypeId(2)),
        ValueType::Aggregate(TypeId(3)),
    );
    let (reads_one, reads_two) = (
        ValueType::Reference(TypeId(4)),
        ValueType::Reference(TypeId(5)),
    );
    let (reads_a, reads_b) = (
        ValueType::Reference(TypeId(6)),
        ValueType::Reference(TypeId(7)),
    );
    let interface = |n: &str, method: &str, reads: ValueType| TypeDefinition::Interface {
        name: n.into(),
        methods: vec![InterfaceMethod {
            name: method.into(),
            function: format!("{n}_{method}"),
            parameters: parameters(&[("s", reads)]),
            return_type: I32,
        }],
        span: Span::EMPTY,
    };
    let mut program = Program {
        types: vec![
            interface("one", "f", reads_one),
            interface("two", "g", reads_two),
            record("b", &[("tag__", U64), ("k", I32)], false),
            record("a", &[("tag__", U64), ("b", b), ("n", I32)], false),
            access(one, false),
            access(two, false),
            access(a, false),
            access(b, false),
        ],
        functions: vec![
            function("a_f", &[("q", reads_a)], I32, vec![ret(reached("q", "n"))]),
            function("b_g", &[("q", reads_b)], I32, vec![ret(reached("q", "k"))]),
            function(
                "by_value",
                &[("x", a)],
                I32,
                vec![ret(call("one_f", vec![lend("x", vec![], reads_one)]))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("aa", a, e(K::Zero(a))),
                    set("aa", vec![field("tag__")], fixed(1, U64)),
                    bind("bb", b, e(K::Zero(b))),
                    set("bb", vec![field("tag__")], fixed(2, U64)),
                    ret(e(K::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(call("by_value", vec![name("aa")])),
                        right: Box::new(call("two_g", vec![lend("bb", vec![], reads_two)])),
                    })),
                ],
            ),
        ],
        implementations: vec![
            Implementation {
                interface: TypeId(0),
                of: TypeId(3),
                functions: vec!["a_f".into()],
            },
            Implementation {
                interface: TypeId(1),
                of: TypeId(2),
                functions: vec!["b_g".into()],
            },
        ],
        ..Program::default()
    };
    for (record, interface, tag) in [(3, 0, 1), (2, 1, 2)] {
        program.claims.tagged.insert(
            TypeId(record),
            Tagged {
                interface: TypeId(interface),
                field: "tag__".into(),
                tag,
            },
        );
    }
    let found = all_shown(&program);
    let named: Vec<(&str, &str, FallbackReason)> = found
        .iter()
        .map(|d| {
            (
                d.fallback.function.as_str(),
                d.fallback.name.as_str(),
                d.fallback.reason,
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            ("by_value", "x", FallbackReason::Unnumbered),
            ("", "two", FallbackReason::InterfaceReached),
        ],
        "{found:?}"
    );
}

/// Where the interface of a method that many records implement and
/// many functions call is not made, and each function that is the
/// method lends its second parameter as the interface, so that each
/// takes an address there, each call of the method is read once for
/// that parameter, and not once for each function that is the method;
/// and where each caller passes the method what it is given, which
/// takes an address, each function that is the method is held to take
/// one there once, and not once for each caller. With `count` records
/// and callers, the calls read and the functions held number six for
/// each, and eight more ([`Addressed::reads`]): the method's calls, by
/// the callers and `ask`, for each of its two parameters; the functions
/// that are it, one for each record and `square_area`, for each of its
/// two; each caller's call by `run`, and `peek`'s by each function that
/// is the method; and the calls of `square_new` and of `ask`, and `ask`
/// and `peek` held. Where each call were read for each function that is the method, they
/// would number as many for each pair. So with four times as many
/// records and callers, what is left out is found in less than eight
/// times as long, where a reading of each call for each record would
/// take sixteen. Each size is timed as the least of five runs, the two
/// sizes in turn.
#[test]
fn a_method_many_call_and_many_records_implement_is_read_once_where_it_takes_an_address() {
    let finding = |program: &Program| {
        let started = std::time::Instant::now();
        let found = left_with(program, "run", "q", TypeId(0));
        let took = started.elapsed();
        assert_eq!(found, vec![]);
        took
    };
    let (few, many) = (implemented_and_called(500), implemented_and_called(2000));
    for (program, count) in [(&few, 500), (&many, 2000)] {
        assert_eq!(all_shown(program), vec![]);
        let before = Addressed::reads();
        finding(program);
        assert_eq!(Addressed::reads() - before, 6 * count + 8, "{count}");
    }
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        least_few = least_few.min(finding(&few));
        least_many = least_many.min(finding(&many));
    }
    assert!(
        least_many < least_few * 8,
        "{least_many:?} for 2000 callers and records, {least_few:?} for 500"
    );
}

/// The program of [`implemented_by_many`], where the method takes a
/// second reference to the interface, which each caller passes what it
/// is given as and `ask` what it is given, and each function that is
/// the method for one of the records it adds lends as the interface to
/// `peek`.
fn implemented_and_called(count: usize) -> Program {
    let mut program = implemented_by_many(count);
    let twice = |s: &str| call("shape_area", vec![name(s), name(s)]);
    if let TypeDefinition::Interface { methods, .. } = &mut program.types[0] {
        methods[0]
            .parameters
            .push(Parameter::new("t", READS, Span::EMPTY));
    }
    for f in &mut program.functions {
        if f.name == "square_area" || f.name.starts_with("area") {
            f.parameters.push(Parameter::new("t", READS, Span::EMPTY));
        }
        if f.name.starts_with("area") {
            f.body = vec![ret(call(
                "peek",
                vec![lend("t", vec![Projection::Target], READS)],
            ))];
        }
        if f.name == "ask" {
            f.body = vec![ret(twice("s"))];
        }
        if f.name.starts_with("use") {
            f.body = vec![ret(twice("s"))];
        }
    }
    program.functions.push(function(
        "peek",
        &[("s", READS)],
        I32,
        vec![ret(fixed(0, I32))],
    ));
    program
}

/// The program of [`shapes`] with `count` more records that hold their
/// numbers and implement the interface, each with its own function for
/// the method, and `count` functions that each call the method on the
/// reference they are given, to each of which `run` lends `q`.
fn implemented_by_many(count: usize) -> Program {
    let mut program = shapes();
    let mut calls = vec![];
    for i in 0..count {
        let id = TypeId(program.types.len() as u32);
        program.types.extend([
            record(
                &format!("square{i}"),
                &[("tag__", U64), ("side", I32)],
                false,
            ),
            access(ValueType::Aggregate(id), false),
        ]);
        let reads = ValueType::Reference(TypeId(id.0 + 1));
        program.functions.extend([
            function(
                &format!("area{i}"),
                &[("q", reads)],
                I32,
                vec![ret(reached("q", "side"))],
            ),
            function(
                &format!("use{i}"),
                &[("s", READS)],
                I32,
                vec![ret(call("shape_area", vec![name("s")]))],
            ),
        ]);
        program.implementations.push(Implementation {
            interface: TypeId(0),
            of: id,
            functions: vec![format!("area{i}")],
        });
        program.claims.tagged.insert(
            id,
            Tagged {
                interface: TypeId(0),
                field: "tag__".into(),
                tag: i as u64 + 2,
            },
        );
        calls.push(evaluate(call(
            &format!("use{i}"),
            vec![lend("q", vec![], READS)],
        )));
    }
    body(&mut program, "run").splice(2..2, calls);
    program
}

/// The program of [`shapes`] where `run` lends `q` to each of `count`
/// functions that lend it as the interface, and to each of a chain of
/// `count` functions that each pass it on to the next, the last lending
/// it as the interface.
fn calling_many(count: usize) -> Program {
    let mut program = shapes();
    let asked = || call("ask", vec![lend("r", vec![Projection::Target], READS)]);
    let mut calls = vec![];
    for i in 0..count {
        let next = if i + 1 < count {
            call(&format!("pass{}", i + 1), vec![name("r")])
        } else {
            asked()
        };
        program.functions.extend([
            function(
                &format!("look{i}"),
                &[("r", SQUARE_READS)],
                I32,
                vec![ret(asked())],
            ),
            function(
                &format!("pass{i}"),
                &[("r", SQUARE_READS)],
                I32,
                vec![ret(next)],
            ),
        ]);
        for callee in [format!("look{i}"), format!("pass{i}")] {
            calls.push(evaluate(call(
                &callee,
                vec![lend("q", vec![], SQUARE_READS)],
            )));
        }
    }
    body(&mut program, "run").splice(2..2, calls);
    program
}

/// The program of [`shapes`] with a chain of `count` functions that
/// each pass what they are given on to the next, the last lending it as
/// the interface, and one that each pass it on to the next, the last
/// writing its number; `run` calls the first of each.
fn chains(count: usize) -> Program {
    let mut program = shapes();
    for i in 0..count {
        let (next, fill) = if i + 1 < count {
            (
                call(&format!("pass{}", i + 1), vec![name("r")]),
                evaluate(call(&format!("fill{}", i + 1), vec![name("w")])),
            )
        } else {
            (
                call("ask", vec![lend("r", vec![Projection::Target], READS)]),
                set("w", vec![Projection::Target, field("tag__")], fixed(1, U64)),
            )
        };
        program.functions.extend([
            function(
                &format!("pass{i}"),
                &[("r", SQUARE_READS)],
                I32,
                vec![ret(next)],
            ),
            function(
                &format!("fill{i}"),
                &[("w", SQUARE_WRITES)],
                ValueType::Unit,
                vec![fill],
            ),
        ]);
    }
    body(&mut program, "run").splice(
        2..2,
        [
            evaluate(call("pass0", vec![lend("q", vec![], SQUARE_READS)])),
            bind("z", SQUARE, e(K::Zero(SQUARE))),
            evaluate(call("fill0", vec![lend("z", vec![], SQUARE_WRITES)])),
            evaluate(call("ask", vec![lend("z", vec![], READS)])),
        ],
    );
    program
}

/// [`shapes`] with a record `wide` of `count` fields, each set by its
/// name in a variable of it and stored through an address, in a
/// function `fill`.
fn wide(count: usize) -> Program {
    let mut program = shapes();
    let wide = ValueType::Aggregate(TypeId(program.types.len() as u32));
    let names: Vec<String> = (0..count).map(|i| format!("f{i}")).collect();
    program.types.push(TypeDefinition::Record {
        name: "wide".into(),
        fields: names
            .iter()
            .map(|name| Field {
                name: name.clone(),
                value_type: I32,
            })
            .collect(),
        overlapping: false,
        span: Span::EMPTY,
    });
    let mut fill = vec![bind("w", wide, e(K::Zero(wide)))];
    for (i, name) in names.iter().enumerate() {
        fill.push(set("w", vec![field(name)], fixed(i as i64, I32)));
    }
    for name in &names {
        fill.push(store(
            self::name("p"),
            e(K::Field {
                value: Box::new(self::name("w")),
                field: name.clone(),
            }),
        ));
    }
    program.functions.push(function(
        "fill",
        &[("p", ValueType::Pointer)],
        ValueType::Unit,
        fill,
    ));
    program
}

/// The fields of a record of many, each set by its name and read to be
/// stored through an address, are found in an index of the record's
/// fields by name, where what is written over, whether a number is
/// written and what a value stored is are read: not by a scan from the
/// first field for each. With 2000 and with 8000 fields, finding what
/// is shown of a program of four times as many takes less than eight
/// times as long, where a scan for each would take sixteen. Each size
/// is timed as the least of three runs, the two sizes in turn.
#[test]
fn the_fields_of_a_record_of_many_are_found_by_name_in_time_near_linear_in_them() {
    let finding = |program: &Program| {
        let started = std::time::Instant::now();
        let made = Dispatch::made(program, &program.claims, &[]);
        let unheld = Dispatch::unheld(program, &made.records);
        let found = Numbered::shown(program, &program.claims, made, &[], unheld);
        let took = started.elapsed();
        assert_eq!(found, vec![]);
        took
    };
    let (few, many) = (wide(2000), wide(8000));
    for program in [&few, &many] {
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    }
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(finding(&few));
        least_many = least_many.min(finding(&many));
    }
    assert!(
        least_many < least_few * 8,
        "8000 fields took {least_many:?}, 2000 {least_few:?}"
    );
}

/// The interfaces `one`, implemented by the record `a`, and `getter`,
/// whose method gives a reference to an `a`, implemented by `count`
/// records that each hold an `a`, each with its own function for the
/// method, which lends its `a`. `from` calls the method `count` times
/// on the `getter` it is given, binds each `a` it gives and lends it as
/// `one`; `run` lends `from` the first record, its number written.
fn gotten_by_many(count: usize) -> Program {
    let ty = |at: usize| ValueType::Aggregate(TypeId(at as u32));
    let reads = |at: usize| ValueType::Reference(TypeId(at as u32));
    let (a, one, getter, reads_a) = (ty(2), reads(3), reads(4), reads(5));
    let interface =
        |n: &str, method: &str, reads: ValueType, gives: ValueType| TypeDefinition::Interface {
            name: n.into(),
            methods: vec![InterfaceMethod {
                name: method.into(),
                function: format!("{n}_{method}"),
                parameters: parameters(&[("s", reads)]),
                return_type: gives,
            }],
            span: Span::EMPTY,
        };
    let mut program = Program {
        types: vec![
            interface("one", "f", one, I32),
            interface("getter", "get", getter, reads_a),
            record("a", &[("tag__", U64), ("n", I32)], false),
            access(ty(0), false),
            access(ty(1), false),
            access(a, false),
        ],
        functions: vec![function(
            "a_f",
            &[("q", reads_a)],
            I32,
            vec![ret(reached("q", "n"))],
        )],
        ..Program::default()
    };
    program.implementations.push(Implementation {
        interface: TypeId(0),
        of: TypeId(2),
        functions: vec!["a_f".into()],
    });
    program.claims.tagged.insert(
        TypeId(2),
        Tagged {
            interface: TypeId(0),
            field: "tag__".into(),
            tag: 1,
        },
    );
    let mut from = vec![];
    for i in 0..count {
        let record_at = program.types.len();
        program.types.extend([
            record(&format!("r{i}"), &[("tag__", U64), ("a", a)], false),
            access(ty(record_at), false),
        ]);
        let function_name = format!("r{i}_get");
        program.functions.push(function(
            &function_name,
            &[("q", reads(record_at + 1))],
            reads_a,
            vec![ret(lend(
                "q",
                vec![Projection::Target, field("a")],
                reads_a,
            ))],
        ));
        program.implementations.push(Implementation {
            interface: TypeId(1),
            of: TypeId(record_at as u32),
            functions: vec![function_name],
        });
        program.claims.tagged.insert(
            TypeId(record_at as u32),
            Tagged {
                interface: TypeId(1),
                field: "tag__".into(),
                tag: 2 + i as u64,
            },
        );
        let t = format!("t{i}");
        from.push(bind(&t, reads_a, call("getter_get", vec![name("g")])));
        from.push(evaluate(call(
            "one_f",
            vec![lend(&t, vec![Projection::Target], one)],
        )));
    }
    from.push(ret(fixed(0, I32)));
    program
        .functions
        .push(function("from", &[("g", getter)], I32, from));
    program.functions.push(function(
        "run",
        &[],
        I32,
        vec![
            bind("r", ty(6), e(K::Zero(ty(6)))),
            set("r", vec![field("tag__")], fixed(2, U64)),
            ret(call("from", vec![lend("r", vec![], getter)])),
        ],
    ));
    program
}

/// Where the result of a method of an interface is an address, each
/// function that is the method is held to give one once, and its calls
/// are read for where what they give goes once, and not once for each
/// call that gives what is reached nor for each function that gives it.
/// With `count` records and calls, the functions held and the calls
/// read number five for each, and two more ([`Addressed::reads`]): the
/// functions that are `getter_get`, held to give an address and to take
/// one, and its calls in `from`, read for where their results go and
/// for the argument they are given; the calls of `one_f` in `from`; and
/// `a_f`, held to take one, and the call of `from` by `run`. Where each
/// call that reaches the method's result held each function that is
/// it, and each function that gives one read each call of the method,
/// they would number as many for each pair. So with four times as many
/// records and calls, what is shown is found in less than eight times
/// as long, where those readings would take sixteen. Each size is
/// timed as the least of five runs, the two sizes in turn.
#[test]
fn a_method_many_call_and_many_records_implement_is_read_once_where_it_gives_an_address() {
    let finding = |program: &Program, count: usize| {
        let started = std::time::Instant::now();
        let found = all_shown(program);
        let took = started.elapsed();
        let named: Vec<(&str, FallbackReason)> = found
            .iter()
            .map(|d| (d.fallback.name.as_str(), d.fallback.reason))
            .collect();
        let names: Vec<String> = (0..count).map(|i| format!("t{i}")).collect();
        let mut expected: Vec<(&str, FallbackReason)> = names
            .iter()
            .map(|t| (t.as_str(), FallbackReason::Unnumbered))
            .collect();
        expected.push(("getter", FallbackReason::InterfaceReached));
        assert_eq!(named, expected, "{count}");
        took
    };
    let (few, many) = (gotten_by_many(500), gotten_by_many(2000));
    for (program, count) in [(&few, 500), (&many, 2000)] {
        let before = Addressed::reads();
        finding(program, count);
        assert_eq!(Addressed::reads() - before, 5 * count + 2, "{count}");
    }
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        least_few = least_few.min(finding(&few, 500));
        least_many = least_many.min(finding(&many, 2000));
    }
    assert!(
        least_many < least_few * 8,
        "{least_many:?} for 2000 calls and records, {least_few:?} for 500"
    );
}
