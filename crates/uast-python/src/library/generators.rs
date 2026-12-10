//! Python's generators on the evaluator's: `yield`, `yield from`, and the
//! methods a generator has (`send`, `throw`, `close`).

use crate::intrinsic::Intrinsic;
use crate::library::builtins::raise;
use crate::library::exception_class::ExceptionClass;
use crate::library::helpers::{Outcome, arg, intrinsic, method};
use std::rc::Rc;
use uast_eval::{
    Arguments, Cursor, Exception, Generator, Interpreter, Map, Resume, Resumed, Steps, Value,
};

/// The generator `value` is, if it is one.
pub(crate) fn generator_of(value: &Value) -> Option<Rc<Generator>> {
    match value {
        Value::Opaque(any) => any.clone().downcast::<Generator>().ok(),
        _ => None,
    }
}

/// The natives the lowering calls: making a generator, and giving values
/// from one.
pub(crate) fn natives(m: &mut Map) {
    intrinsic(m, Intrinsic::Generator, |i, a| {
        let body = arg(i, &a, 0, "body")?;
        let name = match a.positional.get(1) {
            Some(Value::Str(name)) => name.to_string(),
            _ => "generator".to_string(),
        };
        i.generator(body, &name)
    });
    intrinsic(m, Intrinsic::Yield, |i, a| {
        // Nothing of the value stays on this stack while it is
        // stopped, where the collector cannot see it.
        let value = a.positional.into_iter().next().unwrap_or(Value::None);
        i.suspend(value)
    });
    intrinsic(m, Intrinsic::YieldFrom, yield_from);
}

/// Whether the exception `value` is of the built-in class `class` or one
/// derived from it.
fn is(i: &mut Interpreter, value: &Value, class: ExceptionClass) -> bool {
    match (value, i.host().global(class.name())) {
        (Value::Object(o), Some(Value::Class(c))) => o.class.derives(&c),
        _ => false,
    }
}

/// `yield from iterable`: gives each value it gives, passing what this
/// generator is resumed with on to it when it is a generator, and is what
/// it returns.
fn yield_from(i: &mut Interpreter, a: Arguments) -> Outcome {
    let iterable = arg(i, &a, 0, "iterable")?;
    drop(a);
    if generator_of(&iterable).is_none() {
        // The generator running keeps the steps, not this stack: what
        // they hold (a list gone through as it is) is then counted by
        // the collector while the generator is stopped here.
        let mut turns = i.turns(iterable)?;
        while let Some(value) = i.turn(&mut turns)? {
            i.suspend(value)?;
        }
        return Ok(Value::None);
    }
    // The generator is kept by the one running, not here: this one's
    // stack is not seen by the collector while it is stopped.
    if let Err(iterable) = i.set_aside(iterable) {
        // No generator is running: giving the first value says so.
        let inner = generator_of(&iterable);
        return delegate(i, &mut || inner.clone());
    }
    let result = delegate(i, &mut || None);
    i.take_aside();
    result
}

/// Gives each value the generator set aside gives (or the one `outside`
/// names, when none is running to set it aside in).
fn delegate(i: &mut Interpreter, outside: &mut dyn FnMut() -> Option<Rc<Generator>>) -> Outcome {
    let inner = |i: &mut Interpreter, outside: &mut dyn FnMut() -> Option<Rc<Generator>>| {
        outside().or_else(|| i.aside().as_ref().and_then(generator_of))
    };
    let mut input = Resume::Send(Value::None);
    loop {
        let Some(generator) = inner(i, outside) else {
            return Ok(Value::None);
        };
        let resumed = i.resume(&generator, input)?;
        drop(generator);
        match resumed {
            Resumed::Returned(value) => return Ok(value),
            Resumed::Yielded(value) => {
                input = match i.suspend(value) {
                    Ok(sent) => Resume::Send(sent),
                    Err(e) if is(i, &e.value, ExceptionClass::GeneratorExit) => {
                        if let Some(generator) = inner(i, outside) {
                            close(i, &generator)?;
                        }
                        return Err(e);
                    }
                    Err(e) => Resume::Throw(e),
                };
            }
        }
    }
}

/// Resumes `generator`, giving what it yields and raising StopIteration
/// with what it returns.
fn advance(i: &mut Interpreter, generator: &Rc<Generator>, input: Resume) -> Outcome {
    match i.resume(generator, input)? {
        Resumed::Yielded(value) => Ok(value),
        Resumed::Returned(value) => {
            let args = if matches!(value, Value::None) {
                vec![]
            } else {
                vec![value]
            };
            Err(raise(i, ExceptionClass::StopIteration, args))
        }
    }
}

/// `next(generator)`, or `default` when it has finished.
pub(crate) fn next(
    i: &mut Interpreter,
    generator: &Rc<Generator>,
    default: Option<Value>,
) -> Outcome {
    match (advance(i, generator, Resume::Send(Value::None)), default) {
        (Err(e), Some(default)) if is(i, &e.value, ExceptionClass::StopIteration) => Ok(default),
        (result, _) => result,
    }
}

/// `generator.close()`: GeneratorExit raised where it stopped, which it
/// may only let through.
fn close(i: &mut Interpreter, generator: &Rc<Generator>) -> Outcome {
    let exit = raise(i, ExceptionClass::GeneratorExit, vec![]);
    match i.close(generator, exit) {
        Ok(()) => Ok(Value::None),
        Err(e)
            if is(i, &e.value, ExceptionClass::GeneratorExit)
                || is(i, &e.value, ExceptionClass::StopIteration) =>
        {
            Ok(Value::None)
        }
        Err(e) => Err(e),
    }
}

/// The exception `throw(type, value)` raises: the object given, or one
/// made of the class given.
fn thrown(i: &mut Interpreter, a: &Arguments) -> Result<Exception, Exception> {
    let kind = arg(i, a, 0, "type")?;
    let value = match &kind {
        Value::Class(_) => {
            let args = match a.positional.get(1) {
                None | Some(Value::None) => vec![],
                Some(Value::Tuple(args)) => args.to_vec(),
                Some(value) => vec![value.clone()],
            };
            i.call(&kind, Arguments::new(args))?
        }
        _ => kind,
    };
    Ok(Exception::raised(value))
}

/// The member `name` of the generator `value`.
pub(crate) fn member(value: &Value, generator: &Generator, name: &str) -> Option<Value> {
    fn of(r: &Value) -> Rc<Generator> {
        generator_of(r).expect("a generator")
    }
    Some(match name {
        "__iter__" => method(name, value, |_, r, _| Ok(r.clone())),
        "__next__" => method(name, value, |i, r, _| {
            advance(i, &of(r), Resume::Send(Value::None))
        }),
        "send" => method(name, value, |i, r, a| {
            let sent = a.positional.first().cloned().unwrap_or(Value::None);
            advance(i, &of(r), Resume::Send(sent))
        }),
        "throw" => method(name, value, |i, r, a| {
            let e = thrown(i, &a)?;
            advance(i, &of(r), Resume::Throw(e))
        }),
        "close" => method(name, value, |i, r, _| close(i, &of(r))),
        "gi_running" => Value::Bool(generator.running()),
        "gi_frame" | "gi_code" | "gi_yieldfrom" => Value::None,
        // A generator is named by its function's qualified path, the
        // last part of which is its name.
        "__qualname__" => Value::str(&generator.name),
        "__name__" => Value::str(generator.name.rsplit('.').next().unwrap_or(&generator.name)),
        _ => return None,
    })
}

/// `iter(value)`: the generator or iterator object that gives its
/// elements. A list's is over the list itself, read as it goes.
pub(crate) fn iterator_of(i: &mut Interpreter, value: &Value) -> Result<Value, Exception> {
    if generator_of(value).is_some() {
        return Ok(value.clone());
    }
    // An iterator the library keeps itself is already one: reading it
    // would drain it before the lazy value that holds it is asked for
    // anything.
    if value
        .opaque::<crate::library::struct_iter::StructIter>()
        .is_some()
    {
        return Ok(value.clone());
    }
    Ok(match i.steps(value)? {
        Steps::Generator(g) => Value::Opaque(g),
        Steps::Iterator(it) => it,
        Steps::Sequence { value, .. } => {
            let module = i.import("_sequence_iteration")?;
            let class = i.member(&module, "Iterator")?;
            i.call(&class, Arguments::new(vec![value]))?
        }
        Steps::List(cursor) => Value::Opaque(cursor),
        Steps::Lazy(made) => Value::Opaque(made),
        Steps::Elements(elements) => Value::Opaque(Rc::new(Cursor::over(elements.collect()))),
    })
}
