//! Generators: functions that stop at each value they give and go on
//! from there when asked for the next.
//!
//! A generator's body runs on a stack of its own, as a coroutine: giving
//! a value switches back to whoever asked for it, and asking again
//! switches back into the body where it stopped. The body may stop
//! anywhere, however deep in the evaluator, so nothing about the
//! evaluator has to be written to be resumable.

use crate::stack;
use crate::{Arguments, ErrorKind, Exception, Fault, Interpreter, Protocol, Value};
use crate::{Resume, Resumed, Steps};
use corosensei::stack::{DefaultStack, Stack};
use corosensei::{Coroutine, CoroutineResult, Yielder};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What resuming passes in: the interpreter, which the body runs on while
/// it runs, and how it is resumed.
type Input = (*mut Interpreter, Resume);

type Body = Coroutine<Input, Value, Result<Value, Exception>, DefaultStack>;

/// How much stack a generator starts with; it grows past this as deeply as
/// its body recurses.
const STACK: usize = 1024 * 1024;

/// How many finished generators' stacks are kept to be used again, so a
/// program making many short-lived generators does not map a stack for
/// each. A cache, not a limit: past it, stacks are made and freed.
const KEPT_STACKS: usize = 64;

thread_local! {
    static STACKS: RefCell<Vec<DefaultStack>> = const { RefCell::new(Vec::new()) };
}

/// A stack for a new generator: a finished one's, or a new one.
fn take_stack() -> std::io::Result<DefaultStack> {
    match STACKS.with(|s| s.borrow_mut().pop()) {
        Some(stack) => Ok(stack),
        None => DefaultStack::new(STACK),
    }
}

/// Keeps a finished generator's stack to be used again.
fn give_back(stack: DefaultStack) {
    STACKS.with(|s| {
        let mut stacks = s.borrow_mut();
        if stacks.len() < KEPT_STACKS {
            stacks.push(stack);
        }
    });
}

/// A generator: its body, run so far, and what it keeps while stopped.
pub struct Generator {
    /// `None` once it has finished.
    body: RefCell<Option<Body>>,
    /// Where the body gives its values, once it has started.
    yielder: Cell<*const Yielder<Input, Value>>,
    /// Whether it has been resumed at all.
    started: Cell<bool>,
    /// The exceptions whose handlers the body was in when it stopped.
    handling: RefCell<Vec<Exception>>,
    /// The scopes of its body's calls, while it is suspended.
    calls: RefCell<Vec<Rc<crate::Scope>>>,
    /// Its stack's limit while it is stopped.
    limit: Cell<Option<usize>>,
    /// The function it runs, for messages.
    pub name: String,
}

impl Generator {
    /// Whether it has finished (or was closed).
    pub fn finished(&self) -> bool {
        self.body.try_borrow().is_ok_and(|b| b.is_none())
    }

    /// Whether its body is running now.
    pub fn running(&self) -> bool {
        self.body.try_borrow_mut().is_err()
    }

    /// Whether it has been resumed at all.
    pub fn started(&self) -> bool {
        self.started.get()
    }
}

impl Drop for Generator {
    fn drop(&mut self) {
        // A body dropped part way is unwound on its own stack; whatever
        // limit that leaves behind is not this one's.
        if let Some(body) = self.body.get_mut().take() {
            let outer = stack::replace_limit(self.limit.get());
            drop(body);
            stack::replace_limit(outer);
        }
    }
}

impl Interpreter {
    /// A generator running `function`, called with no arguments, when it is
    /// first resumed.
    pub fn generator(&mut self, function: Value, name: &str) -> Result<Value, Exception> {
        let stack = take_stack().map_err(|e| {
            self.error(
                ErrorKind::Runtime,
                &format!("cannot make a generator's stack: {e}"),
            )
        })?;
        let limit = stack.limit().get();
        let body = Coroutine::with_stack(stack, move |yielder, (interpreter, first): Input| {
            // SAFETY: the interpreter resuming the body is borrowed for as
            // long as the body runs, and the body runs only inside resume.
            let interpreter = unsafe { &mut *interpreter };
            if let Some(generator) = interpreter.running.last() {
                generator.yielder.set(yielder);
            }
            match first {
                Resume::Throw(e) => Err(e),
                Resume::Send(_) => interpreter.call(&function, Arguments::new(vec![])),
            }
        });
        Ok(Value::Opaque(Rc::new(Generator {
            body: RefCell::new(Some(body)),
            yielder: Cell::new(std::ptr::null()),
            started: Cell::new(false),
            handling: RefCell::new(vec![]),
            calls: RefCell::new(vec![]),
            limit: Cell::new(Some(limit)),
            name: name.to_string(),
        })))
    }

    /// Runs `generator` until it gives its next value or finishes. One that
    /// has finished returns `None` again, or raises what is thrown in.
    pub fn resume(
        &mut self,
        generator: &Rc<Generator>,
        input: Resume,
    ) -> Result<Resumed, Exception> {
        let Ok(mut body) = generator.body.try_borrow_mut() else {
            return Err(self.error(ErrorKind::Value, "generator already executing"));
        };
        let Some(coroutine) = body.as_mut() else {
            return match input {
                Resume::Throw(e) => Err(e),
                Resume::Send(_) => Ok(Resumed::Returned(Value::None)),
            };
        };
        if !generator.started.get()
            && let Resume::Send(value) = &input
            && !matches!(value, Value::None)
        {
            return Err(self.error(
                ErrorKind::Type,
                "can't send non-None value to a just-started generator",
            ));
        }
        generator.started.set(true);
        let base = self.handling.len();
        self.handling.extend(generator.handling.take());
        let calls_base = self.calls.len();
        self.calls.extend(generator.calls.take());
        let outer = stack::replace_limit(generator.limit.get());
        self.running.push(generator.clone());
        let result = coroutine.resume((self as *mut Interpreter, input));
        self.running.pop();
        generator.limit.set(stack::replace_limit(outer));
        let kept = self.handling.split_off(base.min(self.handling.len()));
        let calls = self.calls.split_off(calls_base.min(self.calls.len()));
        match result {
            CoroutineResult::Yield(value) => {
                *generator.handling.borrow_mut() = kept;
                *generator.calls.borrow_mut() = calls;
                Ok(Resumed::Yielded(value))
            }
            CoroutineResult::Return(result) => {
                if let Some(finished) = body.take() {
                    give_back(finished.into_stack());
                }
                match result {
                    // The body's own "no more elements" is a failure, not
                    // its end: callers would take it for the end.
                    Err(e) if self.host().exhausted(&e.value) => {
                        Err(self.error(ErrorKind::Runtime, "generator raised StopIteration"))
                    }
                    result => result.map(Resumed::Returned),
                }
            }
        }
    }

    /// Gives `value` from the generator running now and stops it until it is
    /// resumed, returning the value it is resumed with or raising what is
    /// thrown into it.
    #[inline(never)]
    pub fn suspend(&mut self, value: Value) -> Result<Value, Exception> {
        let Some(generator) = self.running.last().cloned() else {
            return Err(self.error(ErrorKind::Runtime, "yield outside a generator"));
        };
        // SAFETY: the yielder lives on the generator's stack, which is the
        // one running now, for as long as its body has not finished.
        let yielder = unsafe { &*generator.yielder.get() };
        drop(generator);
        let (_, input) = yielder.suspend(value);
        match input {
            Resume::Send(value) => Ok(value),
            Resume::Throw(e) => Err(e),
        }
    }

    /// Finishes `generator` without its body running further when it has not
    /// started, and otherwise raises `exit` where it stopped: what the body
    /// raises comes back (the caller decides which mean it closed), and a
    /// body that goes on to give another value is an error.
    pub fn close(&mut self, generator: &Rc<Generator>, exit: Exception) -> Result<(), Exception> {
        if !generator.started.get() || generator.finished() {
            if let Ok(mut body) = generator.body.try_borrow_mut() {
                let outer = stack::replace_limit(generator.limit.get());
                body.take();
                stack::replace_limit(outer);
            }
            return Ok(());
        }
        match self.resume(generator, Resume::Throw(exit))? {
            Resumed::Returned(_) => Ok(()),
            Resumed::Yielded(_) => {
                Err(self.error(ErrorKind::Runtime, "generator ignored GeneratorExit"))
            }
        }
    }

    /// How a for loop goes through `value`.
    pub fn steps(&mut self, value: &Value) -> Result<Steps, Exception> {
        if let Value::Opaque(any) = value
            && let Ok(generator) = any.clone().downcast::<Generator>()
        {
            return Ok(Steps::Generator(generator));
        }
        if let Value::Object(_) = value
            && let Some(iterator) = self.protocol(value, Protocol::Iterate, vec![])?
        {
            return match &iterator {
                Value::Object(_) => Ok(Steps::Iterator(iterator)),
                Value::Opaque(any) if any.is::<Generator>() => self.steps(&iterator),
                Value::Opaque(_) if self.host().steps_itself(&iterator) => {
                    Ok(Steps::Iterator(iterator))
                }
                _ => Ok(Steps::Elements(self.elements(&iterator)?.into_iter())),
            };
        }
        if let Some(sequence) = self.sequence_steps(value) {
            return Ok(sequence);
        }
        if let Value::Opaque(_) = value
            && self.host().steps_itself(value)
        {
            return Ok(Steps::Iterator(value.clone()));
        }
        Ok(Steps::Elements(self.elements(value)?.into_iter()))
    }

    pub(crate) fn sequence_steps(&mut self, value: &Value) -> Option<Steps> {
        let Value::Object(object) = value else {
            return None;
        };
        if self.host().unwrap(value).is_some() {
            return None;
        }
        let name = self.host().protocol_method(Protocol::Index)?;
        object.class.member(name)?;
        Some(Steps::Sequence {
            value: value.clone(),
            index: 0,
        })
    }

    /// The next element, or `None` when there are no more.
    pub fn step(&mut self, steps: &mut Steps) -> Result<Option<Value>, Exception> {
        match steps {
            Steps::Sequence { value, index } => {
                let argument = Value::Int(*index);
                match self.protocol(value, Protocol::Index, vec![argument]) {
                    Ok(Some(value)) => {
                        *index = index.checked_add(1).ok_or_else(|| {
                            self.error(ErrorKind::Overflow, "sequence index overflow")
                        })?;
                        Ok(Some(value))
                    }
                    Err(e)
                        if self.host().is_kind(&e.value, ErrorKind::Index)
                            || self.host().exhausted(&e.value) =>
                    {
                        Ok(None)
                    }
                    Err(e) => Err(e),
                    Ok(None) => Err(self.error(ErrorKind::Type, "sequence has no index operation")),
                }
            }
            Steps::Elements(elements) => Ok(elements.next()),
            Steps::Generator(generator) => {
                let generator = generator.clone();
                match self.resume(&generator, Resume::Send(Value::None))? {
                    Resumed::Yielded(value) => Ok(Some(value)),
                    Resumed::Returned(_) => Ok(None),
                }
            }
            Steps::Iterator(iterator) => {
                let iterator = iterator.clone();
                match self.protocol(&iterator, Protocol::Next, vec![]) {
                    Ok(Some(value)) => Ok(Some(value)),
                    Ok(None) => Err(self.fault(Fault::Next { value: iterator })),
                    Err(e) if self.host().exhausted(&e.value) => Ok(None),
                    Err(e) => Err(e),
                }
            }
        }
    }
}
