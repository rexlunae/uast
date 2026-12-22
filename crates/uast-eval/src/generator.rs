//! Generators: functions that stop at each value they give and go on
//! from there when asked for the next.
//!
//! A generator's body runs on a stack of its own, as a coroutine: giving
//! a value switches back to whoever asked for it, and asking again
//! switches back into the body where it stopped. The body may stop
//! anywhere, however deep in the evaluator, so nothing about the
//! evaluator has to be written to be resumable.

use crate::edge::Edge;
use crate::stack;
use crate::{Arguments, Cursor, ErrorKind, Exception, Fault, Interpreter, Protocol, Value};
use crate::{Kept, Lazy, Resume, Resumed, Steps, Turns};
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
    /// What its body set aside to go on with when it is resumed (the
    /// generator a `yield from` gives the values of), innermost last. It
    /// is kept here and not on the body's stack, so that the collector
    /// sees it.
    aside: RefCell<Vec<Value>>,
    /// The function its body runs, until it has finished. It is kept
    /// here and not on the body's stack, so that the collector sees it.
    function: RefCell<Option<Value>>,
    /// The steps of the loops its body is in, outermost first, each with
    /// the scope of the turn whose body is running. They are kept here
    /// and not only on the body's stack, so that the collector sees what
    /// they hold; the loop itself holds a [`Kept`].
    loops: RefCell<Vec<(Steps, Option<Rc<crate::Scope>>)>>,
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

    /// What it holds that the collector can follow, each given to `out`:
    /// the function it runs and, while it is stopped, the scopes of its
    /// body's calls and the exceptions being handled there. `None` while
    /// its body is running, when what it holds is on the running stack.
    pub(crate) fn edges(&self, out: &mut dyn FnMut(Edge)) -> Option<()> {
        if self.running() {
            return None;
        }
        if let Some(function) = &*self.function.try_borrow().ok()? {
            out(Edge::Value(function));
        }
        for value in self.aside.try_borrow().ok()?.iter() {
            out(Edge::Value(value));
        }
        for (steps, turn) in self.loops.try_borrow().ok()?.iter() {
            steps.edges(out);
            if let Some(scope) = turn {
                out(Edge::Frame(scope));
            }
        }
        for scope in self.calls.try_borrow().ok()?.iter() {
            out(Edge::Frame(scope));
        }
        for exception in self.handling.try_borrow().ok()?.iter() {
            out(Edge::Value(&exception.value));
        }
        Some(())
    }

    /// Lets go of the function, once the body has finished or will never
    /// run.
    fn finish(&self) {
        if let Ok(mut function) = self.function.try_borrow_mut() {
            function.take();
        }
        if let Ok(mut aside) = self.aside.try_borrow_mut() {
            aside.clear();
        }
        self.end_loop(0);
    }

    /// Keeps `steps` for a loop its body begins, giving how many loops
    /// the body was in already.
    pub(crate) fn begin_loop(&self, steps: Steps) -> usize {
        let mut loops = self.loops.borrow_mut();
        loops.push((steps, None));
        loops.len() - 1
    }

    /// The steps of the loop begun when the body was in `depth` loops,
    /// while they are asked for the loop's next element; nothing is in
    /// their place until they are [returned](Self::return_loop). The
    /// turn before is over: its scope is let go of.
    pub(crate) fn lend_loop(&self, depth: usize) -> Option<Steps> {
        let (steps, turn) = {
            let mut loops = self.loops.try_borrow_mut().ok()?;
            let (place, turn) = loops.get_mut(depth)?;
            let steps = std::mem::replace(place, Steps::Elements(vec![].into_iter()));
            (steps, turn.take())
        };
        // Let go of once nothing here is borrowed.
        drop(turn);
        Some(steps)
    }

    /// Keeps `scope`, the scope of the turn whose body runs now in the
    /// loop begun when the body was in `depth` loops, or lets go of the
    /// one kept when the turn is over.
    pub(crate) fn keep_turn(&self, depth: usize, scope: Option<Rc<crate::Scope>>) {
        let before = match self.loops.try_borrow_mut() {
            Ok(mut loops) => match loops.get_mut(depth) {
                Some((_, place)) => std::mem::replace(place, scope),
                None => scope,
            },
            Err(_) => scope,
        };
        // Let go of once nothing here is borrowed.
        drop(before);
    }

    /// Takes back the steps [lent](Self::lend_loop).
    pub(crate) fn return_loop(&self, depth: usize, steps: Steps) {
        let before = match self.loops.try_borrow_mut() {
            Ok(mut loops) => match loops.get_mut(depth) {
                Some((place, _)) => std::mem::replace(place, steps),
                None => steps,
            },
            Err(_) => steps,
        };
        // Let go of once nothing here is borrowed.
        drop(before);
    }

    /// Lets go of the steps of the loop begun when the body was in
    /// `depth` loops, and of those of every loop begun inside it.
    pub(crate) fn end_loop(&self, depth: usize) {
        let ended = match self.loops.try_borrow_mut() {
            Ok(mut loops) if loops.len() > depth => loops.split_off(depth),
            _ => return,
        };
        // Let go of once nothing here is borrowed: what the steps held
        // may be a generator stopped in loops of its own.
        drop(ended);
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
            let Some(generator) = interpreter.running.last() else {
                return Err(interpreter.error(
                    ErrorKind::Runtime,
                    "a generator's body was run by nothing resuming it",
                ));
            };
            generator.yielder.set(yielder);
            // SAFETY: the generator is held by whoever resumes it for as
            // long as its body runs, and the function is taken out of it
            // only once the body has finished or before it starts.
            let function = unsafe { &*generator.function.as_ptr() };
            match (first, function) {
                (Resume::Throw(e), _) => Err(e),
                (Resume::Send(_), Some(function)) => {
                    interpreter.call(function, Arguments::new(vec![]))
                }
                (Resume::Send(_), None) => Ok(Value::None),
            }
        });
        Ok(Value::Opaque(Rc::new(Generator {
            body: RefCell::new(Some(body)),
            yielder: Cell::new(std::ptr::null()),
            started: Cell::new(false),
            handling: RefCell::new(vec![]),
            calls: RefCell::new(vec![]),
            limit: Cell::new(Some(limit)),
            aside: RefCell::new(vec![]),
            function: RefCell::new(Some(function)),
            loops: RefCell::new(vec![]),
            name: name.to_string(),
        })))
    }

    /// A generator running an already-bound closure body when first resumed.
    pub(crate) fn generator_closure(
        &mut self,
        closure: Rc<crate::Closure>,
        scope: Rc<crate::Scope>,
        name: &str,
    ) -> Result<Value, Exception> {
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
            let Some(generator) = interpreter.running.last() else {
                return Err(interpreter.error(
                    ErrorKind::Runtime,
                    "a generator's body was run by nothing resuming it",
                ));
            };
            generator.yielder.set(yielder);
            match first {
                Resume::Throw(e) => Err(e),
                Resume::Send(_) => interpreter.run_bound_closure(&closure, &scope),
            }
        });
        Ok(Value::Opaque(Rc::new(Generator {
            body: RefCell::new(Some(body)),
            yielder: Cell::new(std::ptr::null()),
            started: Cell::new(false),
            handling: RefCell::new(vec![]),
            calls: RefCell::new(vec![]),
            limit: Cell::new(Some(limit)),
            aside: RefCell::new(vec![]),
            function: RefCell::new(None),
            loops: RefCell::new(vec![]),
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
                generator.finish();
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

    /// Sets `value` aside in the generator running now, for its body to go
    /// on with after it is resumed ([`aside`](Self::aside)) without keeping
    /// it on its stack, where the collector cannot see it. Gives the value
    /// back when no generator is running.
    pub fn set_aside(&mut self, value: Value) -> Result<(), Value> {
        match self.running.last() {
            Some(generator) => {
                generator.aside.borrow_mut().push(value);
                Ok(())
            }
            None => Err(value),
        }
    }

    /// What the generator running now last set aside.
    pub fn aside(&self) -> Option<Value> {
        self.running.last()?.aside.borrow().last().cloned()
    }

    /// Lets go of what the generator running now last set aside.
    pub fn take_aside(&mut self) -> Option<Value> {
        self.running.last()?.aside.borrow_mut().pop()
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
                generator.finish();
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
        if let Value::Opaque(any) = value {
            if let Ok(generator) = any.clone().downcast::<Generator>() {
                return Ok(Steps::Generator(generator));
            }
            // An iterator over a list goes on from where it is, and is
            // moved on by the loop.
            if let Ok(cursor) = any.clone().downcast::<Cursor>() {
                return Ok(Steps::List(cursor));
            }
            if let Ok(lazy) = any.clone().downcast::<Lazy>() {
                return Ok(Steps::Lazy(lazy));
            }
        }
        if let Value::Object(_) = value
            && let Some(iterator) = self.protocol(value, Protocol::Iterate, vec![])?
        {
            return match &iterator {
                Value::Object(_) => Ok(Steps::Iterator(iterator)),
                Value::Opaque(any)
                    if any.is::<Generator>() || any.is::<Cursor>() || any.is::<Lazy>() =>
                {
                    self.steps(&iterator)
                }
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
        // A list, or the list an object of a class deriving from one
        // keeps, is read as the loop goes.
        let kept = match value {
            Value::Object(_) => self.host().unwrap(value),
            _ => None,
        };
        if let Value::List(list) = kept.as_ref().unwrap_or(value) {
            return Ok(Steps::List(Rc::new(Cursor::new(list.clone()))));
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

    /// Begins a loop through `iterable`. While a generator is running,
    /// the generator keeps the loop's steps, and nothing of them or of
    /// `iterable` stays with whoever loops: a generator stopped in the
    /// loop's body has its stack to itself, where the collector cannot
    /// count what is held.
    pub fn turns(&mut self, iterable: Value) -> Result<Turns, Exception> {
        let steps = self.steps(&iterable)?;
        drop(iterable);
        Ok(match self.running.last() {
            Some(generator) => Turns::Kept(Kept::new(generator, steps)),
            None => Turns::Own(steps),
        })
    }

    /// The element of a loop's next turn, or `None` when there are no
    /// more.
    pub fn turn(&mut self, turns: &mut Turns) -> Result<Option<Value>, Exception> {
        match turns {
            Turns::Own(steps) => self.step(steps),
            Turns::Kept(kept) => {
                let Some(mut steps) = kept.take() else {
                    return Ok(None);
                };
                let element = self.step(&mut steps);
                kept.give_back(steps);
                element
            }
        }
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
            Steps::List(cursor) => Ok(cursor.step()),
            Steps::Lazy(lazy) => {
                let lazy = lazy.clone();
                self.advance(&lazy)
            }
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
