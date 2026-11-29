//! Cases from review: equality, identity, keys, literals, argument binding,
//! circular imports, native methods and cycle collection.

use std::cell::RefCell;
use std::rc::Rc;
use uast_core::Span;
use uast_eval::{
    Arguments, BareHost, Class, ErrorKind, Host, HostState, Interpreter, Map, ModuleSource, Native,
    Object, Scope, Value, equal,
};
use uast_semantic::{
    Argument, Expression, ExpressionKind as K, Function, Literal, Parameter, ParameterKind,
    Program, Statement, ValueType,
};

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn name(n: &str) -> Expression {
    e(K::Name(n.into()))
}
fn int(text: &str) -> Expression {
    e(K::Literal(Literal::Integer(text.into())))
}
fn let_(n: &str, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: None,
        value,
        span: Span::EMPTY,
    }
}
fn program(functions: Vec<Function>, body: Vec<Statement>) -> Program {
    Program {
        functions,
        body,
        ..Program::default()
    }
}
fn module(interpreter: &mut Interpreter, p: Program) -> Map {
    match interpreter.run(p).expect("runs") {
        Value::Map(m) => m.borrow().clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn mixed_kinds_are_unequal_in_either_order() {
    let pairs = [
        (Value::Int(1), Value::None),
        (Value::Float(1.5), Value::str("1.5")),
        (Value::str("a"), Value::list(vec![])),
        (Value::Bool(true), Value::str("True")),
        (Value::Bool(false), Value::None),
    ];
    for (a, b) in pairs {
        assert!(!equal(&a, &b), "{a:?} == {b:?}");
        assert!(!equal(&b, &a), "{b:?} == {a:?}");
    }
    assert!(equal(&Value::Int(2), &Value::Float(2.0)));
}

#[test]
fn a_boolean_is_the_number_it_counts_as() {
    // In equality and as a key, as it is in arithmetic and in order: `true`
    // is 1 and `false` is 0.
    for (flag, number) in [(true, 1_i128), (false, 0)] {
        let (flag, int, float) = (
            Value::Bool(flag),
            Value::Int(number),
            Value::Float(number as f64),
        );
        assert!(equal(&flag, &int) && equal(&int, &flag));
        assert!(equal(&flag, &float) && equal(&float, &flag));
        assert_eq!(flag.key(), int.key());
        assert_eq!(flag.key(), float.key());
    }
    assert!(!equal(&Value::Bool(true), &Value::Int(2)));
    assert!(!equal(&Value::Float(0.5), &Value::Bool(false)));
    // One entry, under the key it was first set with.
    let mut map = Map::new();
    map.insert(Value::Int(1), Value::str("one")).unwrap();
    map.insert(Value::Bool(true), Value::str("true")).unwrap();
    assert!(matches!(map.keys()[..], [Value::Int(1)]));
    assert!(matches!(map.get(&Value::Float(1.0)), Ok(Some(Value::Str(s))) if &*s == "true"));
}

#[test]
fn distinct_tuples_are_not_the_same_object() {
    let a = Value::tuple(vec![Value::Int(1)]);
    let b = Value::tuple(vec![Value::Int(1)]);
    assert!(equal(&a, &b));
    assert!(!a.same(&b));
    assert!(a.same(&a.clone()));
}

#[test]
fn equal_numbers_are_one_key_however_large() {
    let big = 10_i128.pow(38);
    let mut map = Map::new();
    map.insert(Value::Int(big), Value::str("int")).unwrap();
    assert!(
        equal(&Value::Int(big), &Value::Float(1e38))
            == map.get(&Value::Float(1e38)).unwrap().is_some()
    );
    // 2^100 is exact in both.
    let exact = 1_i128 << 100;
    map.insert(Value::Int(exact), Value::str("exact")).unwrap();
    assert!(map.get(&Value::Float(exact as f64)).unwrap().is_some());
    assert!(equal(&Value::Int(exact), &Value::Float(exact as f64)));
}

#[test]
fn the_most_negative_integer_literal_reads() {
    let mut interpreter = Interpreter::default();
    let m = module(
        &mut interpreter,
        program(
            vec![],
            vec![let_("n", int("-170141183460469231731687303715884105728"))],
        ),
    );
    assert!(matches!(m.get_str("n"), Some(Value::Int(i128::MIN))));
}

#[test]
fn an_argument_given_twice_is_refused() {
    // def f(a, **more): ...; f(1, a=2)
    let mut more = Parameter::new("more", ValueType::Dynamic, Span::EMPTY);
    more.kind = ParameterKind::Keywords;
    let f = Function {
        name: "f".into(),
        parameters: vec![Parameter::new("a", ValueType::Dynamic, Span::EMPTY), more],
        return_type: ValueType::Dynamic,
        body: vec![],
        span: Span::EMPTY,
    };
    let call = |arguments| {
        program(
            vec![f.clone()],
            vec![
                let_("f", e(K::Function { name: "f".into() })),
                Statement::Evaluate {
                    value: e(K::Invoke {
                        callee: Box::new(name("f")),
                        arguments,
                    }),
                },
            ],
        )
    };
    let twice = Interpreter::default()
        .run(call(vec![
            Argument::Positional(int("1")),
            Argument::Keyword("a".into(), int("2")),
        ]))
        .expect_err("a is given twice");
    assert_eq!(twice.kind, Some(ErrorKind::Type));
    let repeated = Interpreter::default()
        .run(call(vec![
            Argument::Keyword("a".into(), int("1")),
            Argument::Keyword("b".into(), int("2")),
            Argument::Keyword("b".into(), int("3")),
        ]))
        .expect_err("b is given twice");
    assert_eq!(repeated.kind, Some(ErrorKind::Type));
}

/// `a` binds `answer`, then imports `b`, which imports `a` back and reads it.
struct Circular;
impl Host for Circular {
    fn import(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        Ok(Some(ModuleSource::Program(match module {
            "a" => program(
                vec![],
                vec![
                    let_("answer", int("42")),
                    let_("b", e(K::Import { module: "b".into() })),
                ],
            ),
            "b" => program(
                vec![],
                vec![
                    let_("a", e(K::Import { module: "a".into() })),
                    let_(
                        "seen",
                        e(K::Field {
                            value: Box::new(name("a")),
                            field: "answer".into(),
                        }),
                    ),
                ],
            ),
            _ => return Ok(None),
        })))
    }
}

#[test]
fn a_module_imported_back_shows_what_it_has_bound() {
    let mut interpreter = Interpreter::new(Circular);
    let a = interpreter.import("a").expect("imports");
    let b = interpreter.member(&a, "b").unwrap();
    let seen = interpreter.member(&b, "seen").unwrap();
    assert!(matches!(seen, Value::Int(42)));
}

#[test]
fn native_methods_bind_and_plain_natives_do_not() {
    let mut members = Map::new();
    members.insert_str(
        "size",
        Native::method("size", |_, a: Arguments| {
            Ok(Value::Int(a.positional.len() as i128))
        }),
    );
    members.insert_str(
        "plain",
        Native::value("plain", |_, a: Arguments| {
            Ok(Value::Int(a.positional.len() as i128))
        }),
    );
    let class = Rc::new(Class {
        name: "C".into(),
        bases: vec![],
        members: RefCell::new(members),
        constructor: "__init__".into(),
        resolution: Default::default(),
    });
    let object = Value::Object(Rc::new(Object {
        class,
        fields: Rc::new(RefCell::new(Map::new())),
        hash: Default::default(),
        keyed_as: Default::default(),
        host_state: Default::default(),
    }));
    let mut interpreter = Interpreter::default();
    let size = interpreter.member(&object, "size").unwrap();
    let plain = interpreter.member(&object, "plain").unwrap();
    assert!(matches!(
        interpreter.call(&size, Arguments::default()),
        Ok(Value::Int(1))
    ));
    assert!(matches!(
        interpreter.call(&plain, Arguments::default()),
        Ok(Value::Int(0))
    ));
}

#[test]
fn a_callers_scope_keeps_its_bindings_after_the_interpreter_goes() {
    let scope = Scope::root();
    scope.define("seed", Value::Int(42));
    let f = Function {
        name: "f".into(),
        parameters: vec![],
        return_type: ValueType::Dynamic,
        body: vec![],
        span: Span::EMPTY,
    };
    let mut interpreter = Interpreter::new(BareHost);
    interpreter
        .run_in(
            program(
                vec![f],
                vec![let_("f", e(K::Function { name: "f".into() }))],
            ),
            &scope,
        )
        .unwrap();
    drop(interpreter);
    assert!(matches!(scope.lookup("seed"), Some(Value::Int(42))));
    assert!(scope.lookup("f").is_some());
}

#[test]
fn a_list_holding_itself_is_freed() {
    // xs = []; xs.push(xs)
    let mut interpreter = Interpreter::default();
    let m = interpreter
        .run(program(
            vec![],
            vec![
                let_(
                    "xs",
                    e(K::Sequence {
                        value_type: ValueType::Dynamic,
                        elements: vec![],
                    }),
                ),
                Statement::Push {
                    list: name("xs"),
                    value: name("xs"),
                },
            ],
        ))
        .unwrap();
    let Value::Map(map) = &m else { panic!() };
    let Some(Value::List(xs)) = map.borrow().get_str("xs") else {
        panic!()
    };
    let weak = Rc::downgrade(&xs);
    drop(xs);
    // Still reachable through the module the caller holds.
    interpreter.collect();
    assert!(weak.upgrade().is_some(), "a reachable list was freed");
    drop(m);
    drop(interpreter);
    assert!(
        weak.upgrade().is_none(),
        "the cycle outlived the interpreter"
    );
}

#[test]
fn a_closure_cycle_is_freed_while_the_program_runs_on() {
    // def make(): def g(): return g; return 0   -- g's scope holds g
    let g = Function {
        name: "g".into(),
        parameters: vec![],
        return_type: ValueType::Dynamic,
        body: vec![Statement::Return { value: name("g") }],
        span: Span::EMPTY,
    };
    let make = Function {
        name: "make".into(),
        parameters: vec![],
        return_type: ValueType::Dynamic,
        body: vec![
            let_("g", e(K::Function { name: "g".into() })),
            Statement::Return { value: name("g") },
        ],
        span: Span::EMPTY,
    };
    let mut interpreter = Interpreter::default();
    let m = module(
        &mut interpreter,
        program(
            vec![g, make],
            vec![
                let_(
                    "make",
                    e(K::Function {
                        name: "make".into(),
                    }),
                ),
                let_(
                    "kept",
                    e(K::Invoke {
                        callee: Box::new(name("make")),
                        arguments: vec![],
                    }),
                ),
            ],
        ),
    );
    let Some(Value::Function(kept)) = m.get_str("kept") else {
        panic!()
    };
    let made = interpreter
        .call(&m.get_str("make").unwrap(), Arguments::default())
        .unwrap();
    let Value::Function(dropped) = made else {
        panic!()
    };
    let weak = Rc::downgrade(&dropped);
    drop(dropped);
    interpreter.collect();
    assert!(
        weak.upgrade().is_none(),
        "an unreachable closure cycle survived"
    );
    // The one still held works.
    let again = interpreter
        .call(&Value::Function(kept), Arguments::default())
        .unwrap();
    assert!(matches!(again, Value::Function(_)));
}

#[test]
fn an_object_holding_its_own_bound_method_is_freed() {
    let f = Function {
        name: "f".into(),
        parameters: vec![Parameter::new("self", ValueType::Dynamic, Span::EMPTY)],
        return_type: ValueType::Dynamic,
        body: vec![],
        span: Span::EMPTY,
    };
    let mut interpreter = Interpreter::default();
    let m = module(
        &mut interpreter,
        program(
            vec![f],
            vec![let_("f", e(K::Function { name: "f".into() }))],
        ),
    );
    let mut members = Map::new();
    members.insert_str("f", m.get_str("f").unwrap());
    drop(m);
    let object = Value::Object(Rc::new(Object {
        class: Rc::new(Class {
            name: "C".into(),
            bases: vec![],
            members: RefCell::new(members),
            constructor: "__init__".into(),
            resolution: Default::default(),
        }),
        fields: Rc::new(RefCell::new(Map::new())),
        hash: Default::default(),
        keyed_as: Default::default(),
        host_state: Default::default(),
    }));
    let method = interpreter.member(&object, "f").unwrap();
    assert!(matches!(method, Value::Method(_)));
    interpreter.set_member(&object, "saved", method).unwrap();
    let Value::Object(o) = &object else { panic!() };
    let weak = Rc::downgrade(o);
    drop(object);
    interpreter.collect();
    assert!(
        weak.upgrade().is_none(),
        "the object outlived its last holder"
    );
}

/// What a host keeps with an object: one value.
struct Held(RefCell<Value>);
impl HostState for Held {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn values(&self, out: &mut dyn FnMut(&Value)) {
        out(&self.0.borrow());
    }
    fn clear(&self) {
        self.0.replace(Value::None);
    }
}

/// An object of a class with no members, keeping nothing yet.
fn plain_object() -> Rc<Object> {
    Rc::new(Object {
        class: Rc::new(Class {
            name: "C".into(),
            bases: vec![],
            members: RefCell::new(Map::new()),
            constructor: "__init__".into(),
            resolution: Default::default(),
        }),
        fields: Rc::new(RefCell::new(Map::new())),
        hash: Default::default(),
        keyed_as: Default::default(),
        host_state: Default::default(),
    })
}

/// Has `object` keep, where the program does not reach, a list of `items`.
fn keep_list(object: &Rc<Object>, items: Vec<Value>) -> Value {
    let list = Value::list(items);
    assert!(
        object
            .host_state
            .set(Rc::new(Held(RefCell::new(list.clone()))))
            .is_ok()
    );
    list
}

#[test]
fn a_cycle_through_what_the_host_keeps_with_an_object_is_freed() {
    let mut interpreter = Interpreter::default();
    let object = plain_object();
    let list = keep_list(&object, vec![Value::Object(object.clone())]);
    drop(list);
    interpreter.watch(&Value::Object(object.clone()));
    let weak = Rc::downgrade(&object);
    drop(object);
    interpreter.collect();
    assert!(
        weak.upgrade().is_none(),
        "an object held only by what it keeps outlived the collection"
    );
}

#[test]
fn what_the_host_keeps_with_a_reachable_object_is_kept() {
    let mut interpreter = Interpreter::default();
    let outer = plain_object();
    let inner = plain_object();
    keep_list(&outer, vec![Value::Object(inner.clone())]);
    // inner keeps a list holding outer: a cycle the caller reaches.
    keep_list(&inner, vec![Value::Object(outer.clone())]);
    interpreter.watch(&Value::Object(outer.clone()));
    interpreter.watch(&Value::Object(inner.clone()));
    let weak = Rc::downgrade(&inner);
    drop(inner);
    interpreter.collect();
    let inner = weak.upgrade().expect("a reachable object was freed");
    let kept = inner.host_state.get().unwrap();
    let Some(held) = kept.as_any().downcast_ref::<Held>() else {
        panic!()
    };
    let Value::List(items) = &*held.0.borrow() else {
        panic!("what it kept was emptied")
    };
    assert_eq!(items.borrow().len(), 1);
    drop(outer);
}

/// A host that keeps a value the program made.
#[derive(Default)]
struct Keeper {
    kept: Option<Value>,
}
impl Host for Keeper {}

#[test]
fn a_closure_the_host_keeps_is_freed_with_the_interpreter() {
    // def g(): return g   -- the module scope holds g, g holds the scope
    let g = Function {
        name: "g".into(),
        parameters: vec![],
        return_type: ValueType::Dynamic,
        body: vec![Statement::Return { value: name("g") }],
        span: Span::EMPTY,
    };
    let mut interpreter = Interpreter::new(Keeper::default());
    let m = module(
        &mut interpreter,
        program(
            vec![g],
            vec![let_("g", e(K::Function { name: "g".into() }))],
        ),
    );
    let Some(Value::Function(g)) = m.get_str("g") else {
        panic!()
    };
    drop(m);
    let weak = Rc::downgrade(&g);
    interpreter.host_as::<Keeper>().unwrap().kept = Some(Value::Function(g));
    drop(interpreter);
    assert!(
        weak.upgrade().is_none(),
        "the host's closure outlived it all"
    );
}

#[test]
fn reading_a_member_again_does_not_watch_it_again() {
    let mut fields = Map::new();
    fields.insert_str("items", Value::list(vec![]));
    let object = Value::Object(Rc::new(Object {
        class: Rc::new(Class {
            name: "C".into(),
            bases: vec![],
            members: RefCell::new(Map::new()),
            constructor: "__init__".into(),
            resolution: Default::default(),
        }),
        fields: Rc::new(RefCell::new(fields)),
        hash: Default::default(),
        keyed_as: Default::default(),
        host_state: Default::default(),
    }));
    let mut interpreter = Interpreter::default();
    let items = interpreter.member(&object, "items").unwrap();
    let before = interpreter.watched();
    for _ in 0..1000 {
        interpreter.member(&object, "items").unwrap();
        interpreter
            .set_member(&object, "items", items.clone())
            .unwrap();
    }
    assert!(
        interpreter.watched() <= before + 1,
        "{} watched after repeated reads",
        interpreter.watched()
    );
}

#[test]
fn a_cycle_through_a_host_function_attribute_is_freed() {
    // f = <host function>; f.held = [f]
    let mut interpreter = Interpreter::default();
    let function = Native::value("f", |_, _| Ok(Value::None));
    let Value::Native(native) = &function else {
        panic!()
    };
    let weak = Rc::downgrade(native);
    let list = Value::list(vec![function.clone()]);
    interpreter
        .set_member(&function, "held", list)
        .expect("a host function takes attributes");
    drop(function);
    interpreter.collect();
    assert!(
        weak.upgrade().is_none(),
        "the cycle through the attribute outlived the collection"
    );
}

/// What a class keeps of where its members are found holds only while the
/// names of the classes it is searched through are what they were: a key
/// set in or taken from a base's members, and a base's members made
/// another map altogether, are all seen by the next read.
#[test]
fn a_class_sees_its_bases_members_as_they_are_now() {
    let class = |name: &str, bases: Vec<Rc<Class>>| {
        Rc::new(Class {
            name: name.into(),
            bases,
            members: RefCell::new(Map::new()),
            constructor: "__init__".into(),
            resolution: Default::default(),
        })
    };
    let a = class("A", vec![]);
    let b = class("B", vec![a.clone()]);
    let c = class("C", vec![a.clone()]);
    let d = class("D", vec![b.clone(), c.clone()]);
    let int = |v: Option<Value>| match v {
        Some(Value::Int(n)) => Some(n),
        _ => None,
    };
    // Nothing is found, twice: the second read is of what was kept.
    assert_eq!(int(d.member("x")), None);
    assert_eq!(int(d.member("x")), None);
    assert_eq!(int(b.member("x")), None);
    // A key set in a base's members.
    a.members.borrow_mut().insert_str("x", Value::Int(1));
    assert_eq!(int(d.member("x")), Some(1));
    assert_eq!(int(b.member("x")), Some(1));
    // One set in a class searched before it.
    c.members.borrow_mut().insert_str("x", Value::Int(2));
    assert_eq!(int(d.member("x")), Some(2));
    assert_eq!(int(b.member("x")), Some(1));
    // A value set under a key already there.
    c.members.borrow_mut().insert_str("x", Value::Int(3));
    assert_eq!(int(d.member("x")), Some(3));
    // The key taken out again.
    c.members.borrow_mut().remove(&Value::str("x")).unwrap();
    assert_eq!(int(d.member("x")), Some(1));
    // A base's members made another map: what the old one had is gone,
    // and what the new one has, and gets later, is found.
    let mut other = Map::new();
    other.insert_str("y", Value::Int(4));
    *a.members.borrow_mut() = other;
    assert_eq!(int(d.member("x")), None);
    assert_eq!(int(d.member("y")), Some(4));
    assert_eq!(int(d.member("z")), None);
    a.members.borrow_mut().insert_str("z", Value::Int(5));
    assert_eq!(int(d.member("z")), Some(5));
    // The members taken, leaving an empty map in their place.
    drop(std::mem::take(&mut *a.members.borrow_mut()));
    assert_eq!(int(d.member("y")), None);
    a.members.borrow_mut().insert_str("y", Value::Int(6));
    assert_eq!(int(b.member("y")), Some(6));
    assert!(d.derives(&a) && d.derives(&c) && !b.derives(&c));
}

/// A program whose only machine construct is binary32 arithmetic still
/// rounds each result to binary32: 2^24 + 1 is 2^24 in a `float`, and a
/// `float` compared with its own zero is a truth value.
#[test]
fn binary32_arithmetic_alone_rounds_each_result() {
    let float32 = |text: &str| {
        e(K::Convert {
            to: ValueType::Float32,
            value: Box::new(e(K::Literal(Literal::Float(text.into())))),
        })
    };
    let sum = e(K::Binary {
        op: uast_semantic::BinaryOp::Add,
        left: Box::new(float32("16777216.0")),
        right: Box::new(float32("1.0")),
    });
    let nonzero = e(K::Binary {
        op: uast_semantic::BinaryOp::NotEqual,
        left: Box::new(float32("0.5")),
        right: Box::new(e(K::Zero(ValueType::Float32))),
    });
    let mut interpreter = Interpreter::default();
    let m = module(
        &mut interpreter,
        program(vec![], vec![let_("sum", sum), let_("nonzero", nonzero)]),
    );
    assert!(
        matches!(m.get_str("sum"), Some(Value::Float(f)) if f == 16777216.0),
        "{:?}",
        m.get_str("sum")
    );
    assert!(matches!(m.get_str("nonzero"), Some(Value::Bool(true))));
}
