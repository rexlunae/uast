//! Programs in the semantic IR, run by the evaluator.

use std::cell::RefCell;
use std::rc::Rc;
use uast_core::Span;
use uast_eval::{
    Arguments, ErrorKind, Exception, Host, Interpreter, Map, ModuleSource, Native, Value,
};
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Function, Handler, Literal, Parameter,
    ParameterKind, Place, Program, Projection, Statement, ValueType,
};

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn name(n: &str) -> Expression {
    e(K::Name(n.into()))
}
fn int(i: i64) -> Expression {
    e(K::Literal(Literal::Integer(i.to_string())))
}
fn string(s: &str) -> Expression {
    e(K::Literal(Literal::String(s.into())))
}
fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    e(K::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}
fn field(value: Expression, f: &str) -> Expression {
    e(K::Field {
        value: Box::new(value),
        field: f.into(),
    })
}
fn invoke(callee: Expression, arguments: Vec<Argument>) -> Expression {
    e(K::Invoke {
        callee: Box::new(callee),
        arguments,
    })
}
fn positional(values: Vec<Expression>) -> Vec<Argument> {
    values.into_iter().map(Argument::Positional).collect()
}
fn function(n: &str) -> Expression {
    e(K::Function { name: n.into() })
}
fn let_(n: &str, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(ValueType::Dynamic),
        value,
        span: Span::EMPTY,
    }
}
fn assign(n: &str, value: Expression) -> Statement {
    Statement::Assign {
        name: n.into(),
        value,
        span: Span::EMPTY,
    }
}
fn ret(value: Expression) -> Statement {
    Statement::Return { value }
}
fn def(n: &str, parameters: Vec<Parameter>, body: Vec<Statement>) -> Function {
    Function {
        name: n.into(),
        parameters,
        return_type: ValueType::Dynamic,
        body,
        span: Span::EMPTY,
    }
}
fn param(n: &str) -> Parameter {
    Parameter::new(n, ValueType::Dynamic, Span::EMPTY)
}
fn program(functions: Vec<Function>, body: Vec<Statement>) -> Program {
    Program {
        functions,
        body,
        ..Program::default()
    }
}

/// Runs `program` with `host` and gives its top-level bindings.
fn run_with(host: impl Host, program: Program) -> Result<Map, Exception> {
    let mut interpreter = Interpreter::new(host);
    match interpreter.run(program)? {
        Value::Map(map) => Ok(map.borrow().clone()),
        other => panic!("a module is a map, not {other:?}"),
    }
}

fn run(program: Program) -> Map {
    run_with(TestHost::default(), program).expect("the program runs")
}

fn int_of(module: &Map, n: &str) -> i128 {
    match module.get_str(n) {
        Some(Value::Int(i)) => i,
        other => panic!("{n} is {other:?}"),
    }
}

/// A host with `len`, a `math` module and a `helpers` program module.
#[derive(Default)]
struct TestHost {
    printed: Rc<RefCell<Vec<String>>>,
}

impl Host for TestHost {
    fn global(&mut self, name: &str) -> Option<Value> {
        match name {
            "len" => Some(Native::value("len", |interpreter, arguments| {
                let n = interpreter.length(&arguments.positional[0])?;
                Ok(Value::Int(n as i128))
            })),
            _ => None,
        }
    }

    fn import(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        Ok(match module {
            "math" => {
                let mut map = Map::new();
                map.insert_str("answer", Value::Int(42));
                Some(ModuleSource::Value(Value::map(map)))
            }
            // def twice(x): return x * 2
            "helpers" => Some(ModuleSource::Program(program(
                vec![def(
                    "twice",
                    vec![param("x")],
                    vec![ret(binary(BinaryOp::Multiply, name("x"), int(2)))],
                )],
                vec![let_("twice", function("twice")), let_("loaded", int(1))],
            ))),
            _ => None,
        })
    }

    fn print(&mut self, line: &str) {
        self.printed.borrow_mut().push(line.to_string());
    }

    fn exception(&mut self, kind: ErrorKind, message: &str) -> Value {
        Value::tuple(vec![Value::str(kind.name()), Value::str(message)])
    }
}

#[test]
fn closures_share_the_variables_they_close_over() {
    // def make():
    //     n = 0
    //     def bump(): n = n + 1; return n
    //     return bump
    // b = make(); b(); b(); total = b()
    let module = run(program(
        vec![
            def(
                "make",
                vec![],
                vec![
                    let_("n", int(0)),
                    let_("bump", function("bump")),
                    ret(name("bump")),
                ],
            ),
            def(
                "bump",
                vec![],
                vec![
                    assign("n", binary(BinaryOp::Add, name("n"), int(1))),
                    ret(name("n")),
                ],
            ),
        ],
        vec![
            let_("make", function("make")),
            let_("b", invoke(name("make"), vec![])),
            Statement::Evaluate {
                value: invoke(name("b"), vec![]),
            },
            Statement::Evaluate {
                value: invoke(name("b"), vec![]),
            },
            let_("total", invoke(name("b"), vec![])),
        ],
    ));
    assert_eq!(int_of(&module, "total"), 3);
}

#[test]
fn classes_construct_objects_and_bind_methods() {
    // class Point:
    //     def __init__(self, x): self.x = x
    //     def scaled(self, k): return self.x * k
    // class Labelled(Point): pass
    // got = Labelled(4).scaled(3)
    let members = e(K::Namespace {
        body: vec![
            let_("__init__", function("init")),
            let_("scaled", function("scaled")),
        ],
    });
    let module = run(program(
        vec![
            def(
                "init",
                vec![param("self"), param("x")],
                vec![Statement::Set {
                    place: Place {
                        root: "self".into(),
                        path: vec![Projection::Field("x".into())],
                    },
                    value: name("x"),
                    span: Span::EMPTY,
                }],
            ),
            def(
                "scaled",
                vec![param("self"), param("k")],
                vec![ret(binary(
                    BinaryOp::Multiply,
                    field(name("self"), "x"),
                    name("k"),
                ))],
            ),
        ],
        vec![
            let_(
                "Point",
                e(K::Class {
                    name: "Point".into(),
                    bases: vec![],
                    members: Box::new(members),
                    constructor: "__init__".into(),
                }),
            ),
            let_(
                "Labelled",
                e(K::Class {
                    name: "Labelled".into(),
                    bases: vec![name("Point")],
                    members: Box::new(e(K::Map { entries: vec![] })),
                    constructor: "__init__".into(),
                }),
            ),
            let_(
                "got",
                invoke(
                    field(invoke(name("Labelled"), positional(vec![int(4)])), "scaled"),
                    positional(vec![int(3)]),
                ),
            ),
        ],
    ));
    assert_eq!(int_of(&module, "got"), 12);
}

#[test]
fn handlers_take_exceptions_of_their_class_and_finally_always_runs() {
    // class Oops: pass
    // log = []
    // try:
    //     try: raise Oops
    //     finally: log.append("inner")
    // except Oops as caught: log.append("caught")
    // try: {}["missing"]
    // except: log.append("key")
    let push = |s: &str| Statement::Push {
        list: name("log"),
        value: string(s),
    };
    let module = run(program(
        vec![],
        vec![
            let_(
                "Oops",
                e(K::Class {
                    name: "Oops".into(),
                    bases: vec![],
                    members: Box::new(e(K::Map { entries: vec![] })),
                    constructor: "__init__".into(),
                }),
            ),
            let_(
                "log",
                e(K::Sequence {
                    value_type: ValueType::Dynamic,
                    elements: vec![],
                }),
            ),
            Statement::Try {
                body: vec![Statement::Try {
                    body: vec![Statement::Raise {
                        value: Some(name("Oops")),
                    }],
                    handlers: vec![],
                    else_body: vec![],
                    finally_body: vec![push("inner")],
                }],
                handlers: vec![Handler {
                    matches: Some(name("Oops")),
                    name: Some("caught".into()),
                    body: vec![push("caught")],
                }],
                else_body: vec![],
                finally_body: vec![],
            },
            Statement::Try {
                body: vec![Statement::Evaluate {
                    value: e(K::Index {
                        value: Box::new(e(K::Map { entries: vec![] })),
                        index: Box::new(string("missing")),
                    }),
                }],
                handlers: vec![Handler {
                    matches: None,
                    name: Some("error".into()),
                    body: vec![push("key")],
                }],
                else_body: vec![],
                finally_body: vec![],
            },
        ],
    ));
    let Some(Value::List(log)) = module.get_str("log") else {
        panic!("no log");
    };
    let log: Vec<String> = log.borrow().iter().map(|v| format!("{v:?}")).collect();
    assert_eq!(log, ["\"inner\"", "\"caught\"", "\"key\""]);
}

#[test]
fn an_uncaught_error_reaches_the_caller_as_the_hosts_exception() {
    let error = run_with(
        TestHost::default(),
        program(vec![], vec![let_("x", name("nowhere"))]),
    )
    .expect_err("an unbound name raises");
    assert_eq!(error.kind, Some(ErrorKind::Name));
    let Value::Tuple(parts) = &error.value else {
        panic!("{:?}", error.value)
    };
    assert_eq!(format!("{:?}", parts[0]), "\"name error\"");
}

#[test]
fn loops_iterate_maps_and_break_out_by_label() {
    // total = 0
    // outer: for k in {"a": 1, "b": 2, "c": 3}:
    //     for j in (1, 2): if k == "c": break outer; total = total + j
    let map = e(K::Map {
        entries: vec![
            (string("a"), int(1)),
            (string("b"), int(2)),
            (string("c"), int(3)),
        ],
    });
    let module = run(program(
        vec![],
        vec![
            let_("total", int(0)),
            Statement::ForEach {
                name: "k".into(),
                iterable: map,
                label: Some("outer".into()),
                body: vec![Statement::ForEach {
                    name: "j".into(),
                    iterable: e(K::Tuple {
                        elements: vec![int(1), int(2)],
                    }),
                    label: None,
                    body: vec![
                        Statement::If {
                            condition: binary(BinaryOp::Equal, name("k"), string("c")),
                            then_body: vec![Statement::Break {
                                label: Some("outer".into()),
                            }],
                            else_body: vec![],
                        },
                        assign("total", binary(BinaryOp::Add, name("total"), name("j"))),
                    ],
                }],
            },
        ],
    ));
    assert_eq!(int_of(&module, "total"), 6);
}

#[test]
fn operators_follow_floor_division_and_membership() {
    let module = run(program(
        vec![],
        vec![
            let_("q", binary(BinaryOp::FloorDivide, int(-7), int(2))),
            let_("r", binary(BinaryOp::Modulo, int(-7), int(2))),
            let_("p", binary(BinaryOp::Power, int(2), int(10))),
            let_(
                "found",
                binary(BinaryOp::In, string("ell"), string("hello")),
            ),
            let_(
                "tail",
                e(K::Slice {
                    value: Box::new(string("hello")),
                    start: Some(Box::new(int(-3))),
                    stop: None,
                    step: None,
                }),
            ),
            let_(
                "reversed",
                e(K::Slice {
                    value: Box::new(string("abc")),
                    start: None,
                    stop: None,
                    step: Some(Box::new(int(-1))),
                }),
            ),
        ],
    ));
    assert_eq!(int_of(&module, "q"), -4);
    assert_eq!(int_of(&module, "r"), 1);
    assert_eq!(int_of(&module, "p"), 1024);
    assert!(matches!(module.get_str("found"), Some(Value::Bool(true))));
    assert_eq!(format!("{:?}", module.get_str("tail").unwrap()), "\"llo\"");
    assert_eq!(
        format!("{:?}", module.get_str("reversed").unwrap()),
        "\"cba\""
    );
}

#[test]
fn arguments_bind_by_position_keyword_default_and_rest() {
    // def f(a, b=10, *rest, c, **more): return a + b + len(rest) + c + len(more)
    let mut b = param("b");
    b.default = Some(int(10));
    let mut rest = param("rest");
    rest.kind = ParameterKind::Rest;
    let mut c = param("c");
    c.kind = ParameterKind::KeywordOnly;
    let mut more = param("more");
    more.kind = ParameterKind::Keywords;
    let len = |n: &str| {
        e(K::Call {
            function: "len".into(),
            arguments: vec![name(n)],
        })
    };
    let sum = [name("b"), len("rest"), name("c"), len("more")]
        .into_iter()
        .fold(name("a"), |acc, x| binary(BinaryOp::Add, acc, x));
    let module = run(program(
        vec![def("f", vec![param("a"), b, rest, c, more], vec![ret(sum)])],
        vec![
            let_("f", function("f")),
            // f(1, c=100) = 1 + 10 + 0 + 100 + 0
            let_(
                "one",
                invoke(
                    name("f"),
                    vec![
                        Argument::Positional(int(1)),
                        Argument::Keyword("c".into(), int(100)),
                    ],
                ),
            ),
            // f(*[1, 2, 3, 4], c=5, d=6) = 1 + 2 + 2 + 5 + 1
            let_(
                "two",
                invoke(
                    name("f"),
                    vec![
                        Argument::Spread(e(K::Sequence {
                            value_type: ValueType::Dynamic,
                            elements: vec![int(1), int(2), int(3), int(4)],
                        })),
                        Argument::Keyword("c".into(), int(5)),
                        Argument::Keyword("d".into(), int(6)),
                    ],
                ),
            ),
        ],
    ));
    assert_eq!(int_of(&module, "one"), 111);
    assert_eq!(int_of(&module, "two"), 11);
}

#[test]
fn modules_come_from_the_host_and_run_once() {
    // import math, helpers; from helpers import *
    // got = helpers.twice(math.answer)
    let module = run(program(
        vec![],
        vec![
            let_(
                "math",
                e(K::Import {
                    module: "math".into(),
                }),
            ),
            let_(
                "helpers",
                e(K::Import {
                    module: "helpers".into(),
                }),
            ),
            let_(
                "again",
                e(K::Import {
                    module: "helpers".into(),
                }),
            ),
            Statement::Spread {
                from: name("helpers"),
                exclude: vec!["loaded".into()],
            },
            let_(
                "got",
                invoke(
                    field(name("helpers"), "twice"),
                    positional(vec![field(name("math"), "answer")]),
                ),
            ),
            let_("spread", invoke(name("twice"), positional(vec![int(5)]))),
            let_("same", binary(BinaryOp::Is, name("helpers"), name("again"))),
            let_(
                "has_loaded",
                e(K::Bound {
                    name: "loaded".into(),
                }),
            ),
        ],
    ));
    assert_eq!(int_of(&module, "got"), 84);
    assert_eq!(int_of(&module, "spread"), 10);
    assert!(matches!(module.get_str("same"), Some(Value::Bool(true))));
    assert!(matches!(
        module.get_str("has_loaded"),
        Some(Value::Bool(false))
    ));
}

#[test]
fn print_goes_to_the_host() {
    let host = TestHost::default();
    let printed = host.printed.clone();
    run_with(
        host,
        program(
            vec![],
            vec![Statement::Print {
                values: vec![string("n ="), int(3)],
            }],
        ),
    )
    .unwrap();
    assert_eq!(*printed.borrow(), ["n = 3"]);
}

#[test]
fn natives_can_call_back_into_the_program() {
    // apply(f, 20) where f = lambda x: x + 1, through a native
    let mut interpreter = Interpreter::new(TestHost::default());
    let module = interpreter
        .run(program(
            vec![def(
                "inc",
                vec![param("x")],
                vec![ret(binary(BinaryOp::Add, name("x"), int(1)))],
            )],
            vec![let_("inc", function("inc"))],
        ))
        .unwrap();
    let apply = Native::value("apply", |interpreter, arguments: Arguments| {
        let f = arguments.positional[0].clone();
        interpreter.call(&f, Arguments::new(vec![arguments.positional[1].clone()]))
    });
    let inc = interpreter.member(&module, "inc").unwrap();
    let got = interpreter
        .call(&apply, Arguments::new(vec![inc, Value::Int(20)]))
        .unwrap();
    assert!(matches!(got, Value::Int(21)));
}

#[test]
fn dropping_the_interpreter_frees_closures_and_their_scopes() {
    let mut interpreter = Interpreter::default();
    let module = interpreter
        .run(program(
            vec![def("f", vec![], vec![ret(int(1))])],
            vec![let_("f", function("f"))],
        ))
        .unwrap();
    let Value::Map(map) = &module else { panic!() };
    let Some(Value::Function(closure)) = map.borrow().get_str("f") else {
        panic!()
    };
    let weak = Rc::downgrade(&closure);
    drop(closure);
    drop(module);
    drop(interpreter);
    assert!(
        weak.upgrade().is_none(),
        "the closure outlived the interpreter"
    );
}

#[test]
fn an_unbound_variable_hides_outer_ones_until_assigned_again() {
    // x = 1
    // [block] let x; unbind x; seen = Bound(x) ...
    let unbind = |n: &str| Statement::Unbind { name: n.into() };
    let bound = |n: &str| e(K::Bound { name: n.into() });
    let module = run(program(
        vec![],
        vec![
            let_("x", int(1)),
            let_("kept", int(0)),
            let_("dropped", int(0)),
            Statement::If {
                condition: e(K::Literal(Literal::Boolean(true))),
                then_body: vec![
                    let_("x", int(2)),
                    unbind("x"),
                    // The block's own x has no value, so the outer one is
                    // hidden rather than read.
                    assign("kept", bound("x")),
                    assign("x", int(3)),
                    assign("dropped", name("x")),
                ],
                else_body: vec![],
            },
            let_("gone", int(5)),
            unbind("gone"),
        ],
    ));
    assert!(matches!(module.get_str("kept"), Some(Value::Bool(false))));
    assert_eq!(int_of(&module, "dropped"), 3);
    assert_eq!(int_of(&module, "x"), 1);
    // An unbound variable is not one of the module's bindings.
    assert!(module.get_str("gone").is_none());
}

#[test]
fn statements_nest_as_deeply_as_the_program_does() {
    // Each `if` is in the one before it, as the branches of a long chain
    // of conditions are: thousands deep, on a test's small stack.
    let deeper = || assign("depth", binary(BinaryOp::Add, name("depth"), int(1)));
    let mut body = vec![deeper()];
    for _ in 0..3000 {
        body = vec![
            deeper(),
            Statement::If {
                condition: e(K::Literal(Literal::Boolean(true))),
                then_body: body,
                else_body: vec![],
            },
        ];
    }
    body.insert(0, let_("depth", int(0)));
    let module = run(program(vec![], body));
    assert_eq!(int_of(&module, "depth"), 3001);
}

#[test]
fn a_module_kept_as_its_map_is_itself_and_a_dict_is_not() {
    // A host that keeps a module as its map (the default `module_value`):
    // the module is a key by identity and equal only to itself.
    let module = Value::map(Map::namespace());
    let other = Value::map(Map::namespace());
    assert!(uast_eval::equal(&module, &module));
    assert!(!uast_eval::equal(&module, &other));
    assert!(module.key().is_some());
    // A namespace whose keys are data is a module's dictionary (Python's):
    // keyed and compared as any map.
    let dict = || {
        let mut map = Map::namespace();
        map.make_data();
        Value::map(map)
    };
    assert!(uast_eval::equal(&dict(), &dict()));
    assert!(dict().key().is_none());
}
