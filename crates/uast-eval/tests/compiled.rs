//! A program compiled to Rust by hand runs as the evaluator runs it.
//!
//! The program is written twice: as semantic IR, which the evaluator runs,
//! and as the Rust functions a compiler of that IR would write, which call
//! the same operations. Both must print the same, bind the same, and fail
//! with the same error at the same places.

use std::cell::RefCell;
use std::rc::Rc;
use uast_core::Span;
use uast_eval::{
    Arguments, Code, ErrorKind, Exception, Flow, Host, Interpreter, ModuleSource, Scope, Traced,
    Value,
};
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Function, Handler, Literal, Parameter,
    ParameterKind, Program, Statement, ValueType,
};

/// The program, as Python would spell it (`# @n` is where an expression
/// is in the file, where it has a place):
///
/// ```python
/// __file__ = "m.py"
/// def add(a, b=offset * 2):              # the default @20
///     "Adds."
///     return a + b                       # @30
/// def scan(items):
///     total = 0
///     for x in items:
///         try:
///             if x == 2: continue
///             if x == 4: break
///             total = total + x
///         finally:
///             print("seen", x)
///     return total
/// def fail(d):
///     return 1 // d                      # @50
/// offset = 5
/// print(add(1), add(1, b=2))             # @60, @62
/// print(scan([1, 2, 3, 4, 5]))
/// class Point:
///     scale = 3
/// print(Point.scale)
/// try:
///     fail(0)                            # @70
/// except error:
///     print("caught")
///     try:
///         raise
///     except again:
///         print("again")
/// fail(offset - 5)                       # @90
/// ```
fn interpreted() -> Program {
    let e = |kind| Expression::new(kind, Span::EMPTY);
    let at = |start: u64, kind| {
        Expression::new(
            kind,
            Span {
                start,
                end: start + 1,
            },
        )
    };
    let name = |n: &str| e(K::Name(n.into()));
    let int = |i: i64| e(K::Literal(Literal::Integer(i.to_string())));
    let string = |s: &str| e(K::Literal(Literal::String(s.into())));
    let binary = |op, left, right| K::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    };
    let invoke = |callee: &str, arguments| K::Invoke {
        callee: Box::new(name(callee)),
        arguments,
    };
    let bind = |n: &str, value| Statement::Let {
        name: n.into(),
        value_type: Some(ValueType::Dynamic),
        value,
        span: Span::EMPTY,
    };
    let print = |values| Statement::Print { values };
    let when = |condition, then_body| Statement::If {
        condition,
        then_body,
        else_body: vec![],
    };
    let attempt = |body, handlers, finally_body| Statement::Try {
        body,
        handlers,
        else_body: vec![],
        finally_body,
    };
    let def = |n: &str, parameters, body| Function {
        name: n.into(),
        parameters,
        return_type: ValueType::Dynamic,
        body,
        span: Span { start: 7, end: 9 },
    };
    let parameter = |n: &str| Parameter::new(n, ValueType::Dynamic, Span::EMPTY);
    let add = def(
        "add",
        vec![
            parameter("a"),
            Parameter {
                default: Some(at(20, binary(BinaryOp::Multiply, name("offset"), int(2)))),
                ..parameter("b")
            },
        ],
        vec![
            Statement::Evaluate {
                value: string("Adds."),
            },
            Statement::Return {
                value: at(30, binary(BinaryOp::Add, name("a"), name("b"))),
            },
        ],
    );
    let scan = def(
        "scan",
        vec![parameter("items")],
        vec![
            bind("total", int(0)),
            Statement::ForEach {
                name: "x".into(),
                iterable: name("items"),
                body: vec![attempt(
                    vec![
                        when(
                            e(binary(BinaryOp::Equal, name("x"), int(2))),
                            vec![Statement::Continue { label: None }],
                        ),
                        when(
                            e(binary(BinaryOp::Equal, name("x"), int(4))),
                            vec![Statement::Break { label: None }],
                        ),
                        Statement::Assign {
                            name: "total".into(),
                            value: e(binary(BinaryOp::Add, name("total"), name("x"))),
                            span: Span::EMPTY,
                        },
                    ],
                    vec![],
                    vec![print(vec![string("seen"), name("x")])],
                )],
                label: None,
            },
            Statement::Return {
                value: name("total"),
            },
        ],
    );
    let fail = def(
        "fail",
        vec![parameter("d")],
        vec![Statement::Return {
            value: at(50, binary(BinaryOp::FloorDivide, int(1), name("d"))),
        }],
    );
    let function = |n: &str| bind(n, e(K::Function { name: n.into() }));
    Program {
        functions: vec![add, scan, fail],
        body: vec![
            bind("__file__", string("m.py")),
            function("add"),
            function("scan"),
            function("fail"),
            bind("offset", int(5)),
            print(vec![
                at(60, invoke("add", vec![Argument::Positional(int(1))])),
                at(
                    62,
                    invoke(
                        "add",
                        vec![
                            Argument::Positional(int(1)),
                            Argument::Keyword("b".into(), int(2)),
                        ],
                    ),
                ),
            ]),
            print(vec![e(invoke(
                "scan",
                vec![Argument::Positional(e(K::Sequence {
                    value_type: ValueType::Dynamic,
                    elements: (1..=5).map(int).collect(),
                }))],
            ))]),
            bind(
                "Point",
                e(K::Class {
                    name: "Point".into(),
                    bases: vec![],
                    members: Box::new(e(K::Namespace {
                        body: vec![bind("scale", int(3))],
                    })),
                    constructor: "__init__".into(),
                }),
            ),
            print(vec![e(K::Field {
                value: Box::new(name("Point")),
                field: "scale".into(),
            })]),
            attempt(
                vec![Statement::Evaluate {
                    value: at(70, invoke("fail", vec![Argument::Positional(int(0))])),
                }],
                vec![Handler {
                    matches: None,
                    name: Some("error".into()),
                    body: vec![
                        print(vec![string("caught")]),
                        attempt(
                            vec![Statement::Raise { value: None }],
                            vec![Handler {
                                matches: None,
                                name: Some("again".into()),
                                body: vec![print(vec![string("again")])],
                            }],
                            vec![],
                        ),
                    ],
                }],
                vec![],
            ),
            Statement::Evaluate {
                value: at(
                    90,
                    invoke(
                        "fail",
                        vec![Argument::Positional(e(binary(
                            BinaryOp::Subtract,
                            name("offset"),
                            int(5),
                        )))],
                    ),
                ),
            },
        ],
        ..Program::default()
    }
}

/// The same program as a compiled one.
fn compiled() -> Code {
    Code::compiled(module)
        .with_function(
            "add",
            (7, 9),
            &[
                ("a", ParameterKind::Positional, None),
                ("b", ParameterKind::Positional, Some(add_default_b)),
            ],
            Some("Adds."),
            add,
        )
        .with_function(
            "scan",
            (7, 9),
            &[("items", ParameterKind::Positional, None)],
            None,
            scan,
        )
        .with_function(
            "fail",
            (7, 9),
            &[("d", ParameterKind::Positional, None)],
            None,
            fail,
        )
}

type Ran = Result<Flow, Exception>;

fn add_default_b(
    i: &mut Interpreter,
    _code: &Rc<Code>,
    scope: &Rc<Scope>,
) -> Result<Value, Exception> {
    let left = i.lookup("offset", scope).at(scope, 20)?;
    i.binary(BinaryOp::Multiply, &left, &Value::Int(2))
        .at(scope, 20)
}

fn add(i: &mut Interpreter, _code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
    let left = i.lookup("a", scope).at(scope, 30)?;
    let right = i.lookup("b", scope).at(scope, 30)?;
    let value = i.binary(BinaryOp::Add, &left, &right).at(scope, 30)?;
    Ok(Flow::Return(value))
}

fn scan(i: &mut Interpreter, code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
    scope.define("total", Value::Int(0));
    let iterable = i.lookup("items", scope)?;
    let mut turns = i.turns(iterable)?;
    while let Some(element) = i.turn(&mut turns)? {
        let scope = &Scope::child(scope);
        scope.define("x", element);
        turns.keep(scope);
        // Nothing handles what the body raises, and nothing follows it
        // when it does not.
        let outcome = scan_try(i, code, scope);
        {
            let scope = &Scope::child(scope);
            let mut parts = vec![i.display(&Value::str("seen"))];
            let value = i.lookup("x", scope)?;
            parts.push(i.display(&value));
            i.host().print(&parts.join(" "));
        }
        let flow = outcome?;
        if flow.breaks(None) {
            break;
        }
        if flow.continues(None) {
            continue;
        }
        if !flow.is_normal() {
            return Ok(flow);
        }
    }
    Ok(Flow::Return(i.lookup("total", scope)?))
}

fn scan_try(i: &mut Interpreter, _code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
    let scope = &Scope::child(scope);
    let x = i.lookup("x", scope)?;
    let holds = i.binary(BinaryOp::Equal, &x, &Value::Int(2))?;
    if i.truth(&holds)? {
        return Ok(Flow::Continue(None));
    }
    let x = i.lookup("x", scope)?;
    let holds = i.binary(BinaryOp::Equal, &x, &Value::Int(4))?;
    if i.truth(&holds)? {
        return Ok(Flow::Break(None));
    }
    let total = i.lookup("total", scope)?;
    let x = i.lookup("x", scope)?;
    let value = i.binary(BinaryOp::Add, &total, &x)?;
    scope.bind("total", value);
    Ok(Flow::Normal)
}

fn fail(i: &mut Interpreter, _code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
    let right = i.lookup("d", scope).at(scope, 50)?;
    let value = i
        .binary(BinaryOp::FloorDivide, &Value::Int(1), &right)
        .at(scope, 50)?;
    Ok(Flow::Return(value))
}

fn module(i: &mut Interpreter, code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
    scope.define("__file__", Value::str("m.py"));
    for name in ["add", "scan", "fail"] {
        let function = i.closure(code, name, scope)?;
        scope.define(name, function);
    }
    scope.define("offset", Value::Int(5));
    {
        let callee = i.lookup("add", scope).at(scope, 60)?;
        let value = i
            .call(&callee, Arguments::new(vec![Value::Int(1)]))
            .at(scope, 60)?;
        let mut parts = vec![i.display(&value)];
        let callee = i.lookup("add", scope).at(scope, 62)?;
        let mut arguments = Arguments::new(vec![Value::Int(1)]);
        arguments.keywords.push((Rc::from("b"), Value::Int(2)));
        let value = i.call(&callee, arguments).at(scope, 62)?;
        parts.push(i.display(&value));
        i.host().print(&parts.join(" "));
    }
    {
        let callee = i.lookup("scan", scope)?;
        let list = Value::list((1..=5).map(Value::Int).collect());
        let value = i.call(&callee, Arguments::new(vec![list]))?;
        let parts = [i.display(&value)];
        i.host().print(&parts.join(" "));
    }
    {
        let members = i.namespace(code, scope, point_members)?;
        let class = i.class("Point", vec![], &members, "__init__")?;
        scope.define("Point", class);
    }
    {
        let point = i.lookup("Point", scope)?;
        let value = i.member(&point, "scale")?;
        let parts = [i.display(&value)];
        i.host().print(&parts.join(" "));
    }
    let flow = i.attempt(code, scope, module_try, nothing, module_handle)?;
    if !flow.is_normal() {
        return Ok(flow);
    }
    let callee = i.lookup("fail", scope).at(scope, 90)?;
    let offset = i.lookup("offset", scope).at(scope, 90)?;
    let argument = i
        .binary(BinaryOp::Subtract, &offset, &Value::Int(5))
        .at(scope, 90)?;
    i.call(&callee, Arguments::new(vec![argument]))
        .at(scope, 90)?;
    Ok(Flow::Normal)
}

fn point_members(_i: &mut Interpreter, _code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
    scope.define("scale", Value::Int(3));
    Ok(Flow::Normal)
}

fn module_try(i: &mut Interpreter, _code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
    let scope = &Scope::child(scope);
    let callee = i.lookup("fail", scope).at(scope, 70)?;
    i.call(&callee, Arguments::new(vec![Value::Int(0)]))
        .at(scope, 70)?;
    Ok(Flow::Normal)
}

fn module_handle(
    i: &mut Interpreter,
    code: &Rc<Code>,
    scope: &Rc<Scope>,
    exception: Exception,
) -> Ran {
    let inner = Scope::child(scope);
    inner.define("error", exception.value.clone());
    i.run_handler(&exception, code, &inner, module_handler)
}

fn nothing(_i: &mut Interpreter, _code: &Rc<Code>, _scope: &Rc<Scope>) -> Ran {
    Ok(Flow::Normal)
}

fn module_handler(i: &mut Interpreter, code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
    let parts = [i.display(&Value::str("caught"))];
    i.host().print(&parts.join(" "));
    i.attempt(
        code,
        scope,
        raise_again,
        nothing,
        |i, code, scope, exception| {
            let inner = Scope::child(scope);
            inner.define("again", exception.value.clone());
            i.run_handler(&exception, code, &inner, |i, _code, _scope| {
                let parts = [i.display(&Value::str("again"))];
                i.host().print(&parts.join(" "));
                Ok(Flow::Normal)
            })
        },
    )
}

fn raise_again(i: &mut Interpreter, _code: &Rc<Code>, _scope: &Rc<Scope>) -> Ran {
    Err(i.raise_again())
}

/// A module compiled by hand:
///
/// ```python
/// def twice(x):
///     return x * 2
/// print("loading")
/// loaded = twice(21)
/// ```
fn helpers() -> Code {
    fn twice(i: &mut Interpreter, _code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
        let x = i.lookup("x", scope)?;
        Ok(Flow::Return(i.binary(
            BinaryOp::Multiply,
            &x,
            &Value::Int(2),
        )?))
    }
    fn module(i: &mut Interpreter, code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
        let function = i.closure(code, "twice", scope)?;
        scope.define("twice", function);
        i.host().print("loading");
        let callee = i.lookup("twice", scope)?;
        let value = i.call(&callee, Arguments::new(vec![Value::Int(21)]))?;
        scope.define("loaded", value);
        Ok(Flow::Normal)
    }
    Code::compiled(module).with_function(
        "twice",
        (0, 0),
        &[("x", ParameterKind::Positional, None)],
        None,
        twice,
    )
}

/// A host that keeps what is printed and gives `helpers`, a compiled
/// module.
#[derive(Default)]
struct TestHost {
    printed: Rc<RefCell<Vec<String>>>,
}

impl Host for TestHost {
    fn import(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        Ok((module == "helpers").then(|| ModuleSource::Compiled(helpers())))
    }

    fn print(&mut self, line: &str) {
        self.printed.borrow_mut().push(line.to_string());
    }

    fn exception(&mut self, kind: ErrorKind, message: &str) -> Value {
        Value::tuple(vec![Value::str(kind.name()), Value::str(message)])
    }
}

/// What a run of the program printed and how its last statement failed.
fn outcome(run: impl FnOnce(&mut Interpreter) -> Result<Value, Exception>) -> Vec<String> {
    let host = TestHost::default();
    let printed = host.printed.clone();
    let mut interpreter = Interpreter::new(host);
    let failed = run(&mut interpreter).expect_err("the program's last statement fails");
    let mut lines = printed.borrow().clone();
    lines.push(format!("{failed} at {:?}", failed.trace));
    lines
}

#[test]
fn a_compiled_program_runs_as_the_evaluator_runs_it() {
    let interpreted = outcome(|i| i.run(interpreted()));
    assert_eq!(
        interpreted,
        [
            "11 3",
            "seen 1",
            "seen 2",
            "seen 3",
            "seen 4",
            "4",
            "3",
            "caught",
            "again",
            "division by zero: division by zero at [(Some(\"m.py\"), 50), (Some(\"m.py\"), 90)]",
        ]
    );
    assert_eq!(outcome(|i| i.run_code(compiled())), interpreted);
}

#[test]
fn a_compiled_function_keeps_what_is_asked_about_it() {
    let code = Rc::new(compiled());
    let mut interpreter = Interpreter::new(TestHost::default());
    let scope = Scope::root();
    let Value::Function(add) = interpreter.closure(&code, "add", &scope).unwrap() else {
        panic!("a closure is a function");
    };
    let function = add.function();
    assert_eq!(function.name, "add");
    assert_eq!(function.span, Span { start: 7, end: 9 });
    let parameters: Vec<_> = function
        .parameters
        .iter()
        .map(|p| (p.name.as_str(), p.kind, p.default.is_some()))
        .collect();
    assert_eq!(
        parameters,
        [
            ("a", ParameterKind::Positional, false),
            ("b", ParameterKind::Positional, true)
        ]
    );
    // Its docstring is the string its body starts with.
    assert_eq!(
        function.body,
        [Statement::Evaluate {
            value: Expression::new(K::Literal(Literal::String("Adds.".into())), Span::EMPTY)
        }]
    );
}

#[test]
fn a_compiled_function_binds_the_defaults_compiled_for_it() {
    let code = Rc::new(compiled());
    let mut interpreter = Interpreter::new(TestHost::default());
    let scope = Scope::root();
    scope.define("offset", Value::Int(5));
    let add = interpreter.closure(&code, "add", &scope).unwrap();
    let call = |i: &mut Interpreter, positional: Vec<Value>| {
        i.call(
            &add,
            Arguments {
                positional,
                ..Arguments::default()
            },
        )
    };
    // `b` is left out: its compiled default is evaluated in the call.
    let sum = call(&mut interpreter, vec![Value::Int(1)]).unwrap();
    assert!(matches!(sum, Value::Int(11)));
    // `a` has no default.
    let failed = call(&mut interpreter, vec![]).expect_err("a is needed");
    assert_eq!(failed.message, "add needs the argument a");
}

#[test]
fn a_program_the_evaluator_runs_imports_a_compiled_module() {
    // import helpers
    // answer = helpers.loaded
    // import helpers as again
    // eight = again.twice(4)
    let e = |kind| Expression::new(kind, Span::EMPTY);
    let bind = |n: &str, value| Statement::Let {
        name: n.into(),
        value_type: Some(ValueType::Dynamic),
        value,
        span: Span::EMPTY,
    };
    let import = || {
        e(K::Import {
            module: "helpers".into(),
        })
    };
    let member = |of: &str, member: &str| {
        e(K::Field {
            value: Box::new(e(K::Name(of.into()))),
            field: member.into(),
        })
    };
    let host = TestHost::default();
    let printed = host.printed.clone();
    let mut interpreter = Interpreter::new(host);
    let module = interpreter
        .run(Program {
            body: vec![
                bind("helpers", import()),
                bind("answer", member("helpers", "loaded")),
                bind("again", import()),
                bind(
                    "eight",
                    e(K::Invoke {
                        callee: Box::new(member("again", "twice")),
                        arguments: vec![Argument::Positional(e(K::Literal(Literal::Integer(
                            "4".into(),
                        ))))],
                    }),
                ),
            ],
            ..Program::default()
        })
        .unwrap();
    let Value::Map(module) = module else {
        panic!("a module is a map");
    };
    let bound = |name: &str| format!("{:?}", module.borrow().get_str(name));
    assert_eq!(bound("answer"), "Some(42)");
    assert_eq!(bound("eight"), "Some(8)");
    // It ran once.
    assert_eq!(*printed.borrow(), ["loading"]);
}

/// How deep each kind of part goes in [`deep`].
const PARTS: i128 = 1000;

/// One more part gone into, and how many that makes. Each part holds a
/// good deal on the stack, as the functions of a compiled body do.
fn deeper(i: &mut Interpreter, scope: &Rc<Scope>, held: &[u8]) -> Result<i128, Exception> {
    std::hint::black_box(held);
    let Value::Int(depth) = i.lookup("depth", scope)? else {
        unreachable!("the depth is a count")
    };
    scope.bind("depth", Value::Int(depth + 1));
    Ok(depth + 1)
}

/// A body whose parts each run the next: blocks first, then the parts of
/// an expression, then handlers, the last of which gives the exception
/// back.
fn deep() -> Code {
    fn block(i: &mut Interpreter, code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
        let held = [0u8; 16 * 1024];
        if deeper(i, scope, &held)? < PARTS {
            return i.block_part(code, scope, block);
        }
        i.expression_part(code, scope, value)?;
        Ok(Flow::Normal)
    }
    fn value(i: &mut Interpreter, code: &Rc<Code>, scope: &Rc<Scope>) -> Result<Value, Exception> {
        let held = [0u8; 16 * 1024];
        if deeper(i, scope, &held)? < 2 * PARTS {
            return i.expression_part(code, scope, value);
        }
        let raised = i.error(ErrorKind::Value, "from the deepest part");
        i.handlers_part(code, scope, raised, handlers)?;
        Ok(Value::None)
    }
    fn handlers(
        i: &mut Interpreter,
        code: &Rc<Code>,
        scope: &Rc<Scope>,
        exception: Exception,
    ) -> Ran {
        let held = [0u8; 16 * 1024];
        if deeper(i, scope, &held)? < 3 * PARTS {
            return i.handlers_part(code, scope, exception, handlers);
        }
        Err(exception)
    }
    fn module(i: &mut Interpreter, code: &Rc<Code>, scope: &Rc<Scope>) -> Ran {
        scope.define("depth", Value::Int(0));
        match i.block_part(code, scope, block) {
            Err(exception) => {
                let depth = i.lookup("depth", scope)?;
                let line = format!("{exception} from {}", i.display(&depth));
                i.host().print(&line);
                Ok(Flow::Normal)
            }
            Ok(_) => Err(i.error(ErrorKind::Runtime, "the exception was lost")),
        }
    }
    Code::compiled(module)
}

#[test]
fn the_parts_of_a_compiled_body_nest_as_deeply_as_the_program_does() {
    // Three thousand parts, each holding sixteen kilobytes: far more than
    // the stack of the thread a test runs on.
    let host = TestHost::default();
    let printed = host.printed.clone();
    Interpreter::new(host)
        .run_code(deep())
        .expect("the parts run");
    assert_eq!(
        *printed.borrow(),
        ["value error: from the deepest part from 3000"]
    );
}
