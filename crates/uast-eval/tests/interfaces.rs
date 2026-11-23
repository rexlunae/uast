//! References to interfaces, run by the evaluator: a reference reaches
//! the implementation its value was lent as, however many the program
//! has, where it is passed and where memory holds it.
use uast_core::Span;
use uast_eval::{BareHost, Interpreter, Value};
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Field, Function, Hold, Implementation,
    InterfaceMethod, Literal, Parameter, Place, Program, Projection, Signedness, Statement,
    TypeDefinition, TypeId, ValueType,
};

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const SHAPE: ValueType = ValueType::Aggregate(TypeId(0));
/// `&dyn shape`.
const READS: ValueType = ValueType::Reference(TypeId(1));
/// A record that holds one.
const HOLDER: ValueType = ValueType::Aggregate(TypeId(2));
/// A row of them.
const ROW: ValueType = ValueType::Aggregate(TypeId(3));
/// `Option<&dyn shape>`.
const MAYBE: ValueType = ValueType::Reference(TypeId(4));
/// How many types come before the first record that implements `shape`.
const FIRST: u32 = 5;

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn int(value: i64) -> Expression {
    e(K::Literal(Literal::Fixed {
        value: value.to_string(),
        bits: 32,
        signedness: Signedness::Signed,
    }))
}
fn name(n: &str) -> Expression {
    e(K::Name(n.into()))
}
fn add(left: Expression, right: Expression) -> Expression {
    e(K::Binary {
        op: BinaryOp::Add,
        left: Box::new(left),
        right: Box::new(right),
    })
}
fn call(function: &str, arguments: Vec<Expression>) -> Expression {
    e(K::Call {
        function: function.into(),
        arguments,
    })
}
fn bind(n: &str, ty: ValueType, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(ty),
        value,
        span: Span::EMPTY,
    }
}
fn ret(value: Expression) -> Statement {
    Statement::Return { value }
}
fn function(
    n: &str,
    of: &[(&str, ValueType)],
    returns: ValueType,
    body: Vec<Statement>,
) -> Function {
    Function {
        name: n.into(),
        parameters: of
            .iter()
            .map(|(p, t)| Parameter::new(*p, *t, Span::EMPTY))
            .collect(),
        return_type: returns,
        body,
        span: Span::EMPTY,
    }
}
fn lend(root: &str, path: Vec<Projection>, value_type: ValueType) -> Expression {
    e(K::Borrow {
        place: Place {
            root: root.into(),
            path,
        },
        value_type,
    })
}
fn record(n: &str, fields: &[(&str, ValueType)]) -> TypeDefinition {
    TypeDefinition::Record {
        name: n.into(),
        fields: fields
            .iter()
            .map(|(f, t)| Field {
                name: (*f).into(),
                value_type: *t,
            })
            .collect(),
        overlapping: false,
        span: Span::EMPTY,
    }
}
fn access(target: ValueType, nullable: bool) -> TypeDefinition {
    TypeDefinition::Access {
        target,
        hold: Hold::Borrowed { mutable: false },
        nullable,
    }
}
fn field(root: &str, field: &str) -> Expression {
    e(K::Field {
        value: Box::new(name(root)),
        field: field.into(),
    })
}
/// The record that is the implementation at `index`, and the reference
/// its function takes.
fn implementing(index: usize) -> (ValueType, ValueType) {
    let id = FIRST + 2 * index as u32;
    (
        ValueType::Aggregate(TypeId(id)),
        ValueType::Reference(TypeId(id + 1)),
    )
}

/// A program of `count` records that each implement `shape`, the one at
/// `index` with a function that gives its `v` and `index`. For each
/// index in `asked`, a function `at{index}` makes a value of that
/// record and gives what `area` gives of it through references to the
/// interface: one passed to a function that does not know the record,
/// one a record holds between two fields of its own, whose sum is
/// added, and one an array holds.
fn many(count: usize, asked: &[usize]) -> Program {
    let mut types = vec![
        TypeDefinition::Interface {
            name: "shape".into(),
            methods: vec![InterfaceMethod {
                name: "area".into(),
                function: "shape_area".into(),
                parameters: vec![Parameter::new("s", READS, Span::EMPTY)],
                return_type: I32,
            }],
            span: Span::EMPTY,
        },
        access(SHAPE, false),
        record("holder", &[("before", I32), ("s", READS), ("after", I32)]),
        TypeDefinition::Array {
            element: READS,
            length: 2,
        },
        access(SHAPE, true),
    ];
    let mut functions = vec![
        // Which record `a` reaches is not known here.
        function(
            "through",
            &[("a", READS)],
            I32,
            vec![ret(call("shape_area", vec![name("a")]))],
        ),
    ];
    let mut implementations = vec![];
    for index in 0..count {
        let (of, reads) = implementing(index);
        let ValueType::Aggregate(id) = of else {
            unreachable!()
        };
        types.push(record(&format!("r{index}"), &[("v", I32)]));
        types.push(access(of, false));
        let area = format!("area{index}");
        functions.push(function(
            &area,
            &[("q", reads)],
            I32,
            vec![ret(add(
                e(K::Field {
                    value: Box::new(e(K::Target {
                        reference: Box::new(name("q")),
                    })),
                    field: "v".into(),
                }),
                int(index as i64),
            ))],
        ));
        implementations.push(Implementation {
            interface: TypeId(0),
            of: id,
            functions: vec![area],
        });
    }
    for index in asked {
        let (of, _) = implementing(*index);
        let held = |root: &str, step: Projection| {
            call(
                "shape_area",
                vec![lend(root, vec![step, Projection::Target], READS)],
            )
        };
        functions.push(function(
            &format!("at{index}"),
            &[],
            I32,
            vec![
                bind(
                    "x",
                    of,
                    e(K::Record {
                        value_type: of,
                        fields: vec![("v".into(), int(7))],
                    }),
                ),
                bind(
                    "h",
                    HOLDER,
                    e(K::Record {
                        value_type: HOLDER,
                        fields: vec![
                            ("before".into(), int(-5)),
                            ("s".into(), lend("x", vec![], READS)),
                            ("after".into(), int(5)),
                        ],
                    }),
                ),
                bind(
                    "row",
                    ROW,
                    e(K::Array {
                        value_type: ROW,
                        elements: vec![
                            (0, lend("x", vec![], READS)),
                            (1, lend("x", vec![], READS)),
                        ],
                    }),
                ),
                bind(
                    "passed",
                    I32,
                    call("through", vec![lend("x", vec![], READS)]),
                ),
                bind("in_record", I32, held("h", Projection::Field("s".into()))),
                bind("in_array", I32, held("row", Projection::Index(int(1)))),
                ret(add(
                    add(name("passed"), name("in_record")),
                    add(
                        name("in_array"),
                        add(field("h", "before"), field("h", "after")),
                    ),
                )),
            ],
        ));
    }
    Program {
        types,
        functions,
        implementations,
        ..Program::default()
    }
}

/// What each `at{index}` of `program` gives, when all are run one after
/// another; or how the program stopped.
fn evaluated(program: &Program, asked: &[usize]) -> Result<Vec<i128>, String> {
    let names: Vec<String> = asked.iter().map(|index| format!("at{index}")).collect();
    results(program, &names)
}

/// What each of the functions `names` of `program` gives, when all are
/// run one after another; or how the program stopped.
fn results(program: &Program, names: &[String]) -> Result<Vec<i128>, String> {
    let mut program = program.clone();
    for function in names {
        program.body.push(Statement::Let {
            name: format!("result_{function}"),
            value_type: None,
            value: call(function, vec![]),
            span: Span::EMPTY,
        });
    }
    let mut interpreter = Interpreter::new(BareHost);
    let module = interpreter
        .run(program)
        .map_err(|e| format!("{:?}", e.value))?;
    let Value::Map(map) = module else {
        panic!("a module");
    };
    Ok(names
        .iter()
        .map(|function| {
            let result = map.borrow().get_str(&format!("result_{function}"));
            match result {
                Some(Value::Int(n)) => n,
                other => panic!("{function} gave {other:?}"),
            }
        })
        .collect())
}

/// A reference to an interface reaches the implementation its value was
/// lent as whichever it is among the program's: the 65,536th, and the
/// one after it. (Kept in the sixteen bits above an address of 48, the
/// number of the 65,536th was no number at all, which stopped the
/// program, and the next one's was the first's, whose function ran.)
#[test]
fn a_reference_reaches_its_implementation_however_many_there_are() {
    // The one after the 65,536th first: it was taken for the first.
    let asked = [65_536, 0, 1, 65_534, 65_535];
    let program = many(65_537, &asked);
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    // The reference has room beside its address, and the record that
    // holds one keeps its own fields clear of it.
    let layout = |ty| program.layout(ty).map(|layout| (layout.size, layout.align));
    assert_eq!(layout(READS), Some((16, 8)));
    assert_eq!(layout(MAYBE), Some((16, 8)));
    assert_eq!(layout(implementing(0).1), Some((8, 8)));
    assert_eq!(layout(HOLDER), Some((32, 8)));
    assert_eq!(layout(ROW), Some((32, 8)));
    let expected: Vec<i128> = asked.iter().map(|index| 3 * (7 + *index as i128)).collect();
    assert_eq!(evaluated(&program, &asked), Ok(expected));
}

/// A reference to an interface that may reach nothing is told from one
/// that does where memory holds either, and a method called on what
/// reaches nothing runs nothing: the program stops there, as it does
/// reading through a null reference.
#[test]
fn a_reference_that_reaches_nothing_calls_nothing() {
    let (of, _) = implementing(1);
    let is_none = |root: &str| {
        e(K::Binary {
            op: BinaryOp::Equal,
            left: Box::new(name(root)),
            right: Box::new(e(K::Zero(MAYBE))),
        })
    };
    let reached = |root: &str| {
        call(
            "shape_area",
            vec![lend(root, vec![Projection::Target], READS)],
        )
    };
    let choose = |condition: Expression, then: i64, otherwise: Expression| Statement::If {
        condition,
        then_body: vec![ret(int(then))],
        else_body: vec![ret(otherwise)],
    };
    let mut program = many(2, &[]);
    program.functions.extend([
        // 7 + 1, of the second record.
        function(
            "some",
            &[],
            I32,
            vec![
                bind(
                    "x",
                    of,
                    e(K::Record {
                        value_type: of,
                        fields: vec![("v".into(), int(7))],
                    }),
                ),
                bind(
                    "m",
                    MAYBE,
                    e(K::Convert {
                        to: MAYBE,
                        value: Box::new(lend("x", vec![], READS)),
                    }),
                ),
                choose(is_none("m"), -1, reached("m")),
            ],
        ),
        function(
            "none",
            &[],
            I32,
            vec![
                bind("z", MAYBE, e(K::Zero(MAYBE))),
                choose(is_none("z"), -1, reached("z")),
            ],
        ),
        function(
            "through_none",
            &[],
            I32,
            vec![bind("z", MAYBE, e(K::Zero(MAYBE))), ret(reached("z"))],
        ),
    ]);
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    let names = |of: &[&str]| of.iter().map(|n| (*n).to_string()).collect::<Vec<_>>();
    assert_eq!(
        results(&program, &names(&["some", "none"])),
        Ok(vec![8, -1])
    );
    let stopped = results(&program, &names(&["through_none"])).expect_err("stops");
    assert!(stopped.contains("outside every live block"), "{stopped}");
}
