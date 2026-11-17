//! Iterators that make each element when it is asked for.

use crate::{Arguments, ErrorKind, Exception, Fault, Interpreter, Steps, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// An iterator that makes each of its elements when it is asked for, out
/// of what other iterators give then. Nothing is read ahead: a source is
/// asked for no more than the element being made needs, so one that has
/// no end can be gone through as far as wanted, and what is done between
/// two steps is met by the next.
///
/// Each source is an iterator already (what the language's `iter` gives),
/// and is asked for its next element as it is.
pub enum Lazy {
    /// Each element of `source` with its number, counted on from `next`;
    /// no `next` when the count has passed what an integer holds.
    Numbered {
        source: Value,
        next: Cell<Option<i128>>,
    },
    /// One element of each source, together, until one of the sources has
    /// no more. When `strict`, they have to run out together.
    Together { sources: Vec<Value>, strict: bool },
    /// What `function` makes of one element of each source, until one of
    /// the sources has no more.
    Mapped {
        function: Value,
        sources: Vec<Value>,
    },
    /// The elements of `source` that `test` says yes to; without a test,
    /// those that are true.
    Chosen { test: Option<Value>, source: Value },
    /// A list from its last element to its first, read as it is at each
    /// step. `left` elements were yet to give when it was last asked; a
    /// list too short for that by then has no more, and is let go of.
    Backwards {
        list: RefCell<Option<Rc<RefCell<Vec<Value>>>>>,
        left: Cell<usize>,
    },
}

impl Lazy {
    /// A list from its last element to its first.
    pub fn backwards(list: Rc<RefCell<Vec<Value>>>) -> Self {
        let left = Cell::new(list.borrow().len());
        Lazy::Backwards {
            list: RefCell::new(Some(list)),
            left,
        }
    }

    /// The values it holds, each given to `out`.
    pub(crate) fn held(&self, out: &mut dyn FnMut(&Value)) {
        match self {
            Lazy::Numbered { source, .. } => out(source),
            Lazy::Together { sources, .. } => sources.iter().for_each(out),
            Lazy::Mapped { function, sources } => {
                out(function);
                sources.iter().for_each(out);
            }
            Lazy::Chosen { test, source } => {
                test.iter().for_each(&mut *out);
                out(source);
            }
            Lazy::Backwards { list, .. } => {
                if let Ok(list) = list.try_borrow()
                    && let Some(list) = &*list
                {
                    out(&Value::List(list.clone()));
                }
            }
        }
    }
}

impl Interpreter {
    /// The next element of `iterator`, a value that is an iterator
    /// already, or `None` when it has no more. It is asked as it is:
    /// nothing is made of it first, as [`steps`](Self::steps) makes an
    /// iterator of what is not one.
    pub fn next_of(&mut self, iterator: &Value) -> Result<Option<Value>, Exception> {
        let mut steps = match iterator {
            Value::Opaque(any) => {
                if let Ok(generator) = any.clone().downcast::<crate::Generator>() {
                    Steps::Generator(generator)
                } else if let Some(cursor) = any.downcast_ref::<crate::Cursor>() {
                    return Ok(cursor.step());
                } else if let Ok(lazy) = any.clone().downcast::<Lazy>() {
                    return self.advance(&lazy);
                } else {
                    Steps::Iterator(iterator.clone())
                }
            }
            _ => Steps::Iterator(iterator.clone()),
        };
        self.step(&mut steps)
    }

    /// The next element `lazy` makes, or `None` when it has no more.
    ///
    /// What is raised while the element is made to say that an iterator
    /// has no more (by a function it calls, or a test) says so of this
    /// one too: whoever asked cannot tell the two apart.
    pub fn advance(&mut self, lazy: &Lazy) -> Result<Option<Value>, Exception> {
        match self.made(lazy) {
            Err(e) if self.host().exhausted(&e.value) => Ok(None),
            made => made,
        }
    }

    /// The next element `lazy` makes, with whatever making it raises.
    fn made(&mut self, lazy: &Lazy) -> Result<Option<Value>, Exception> {
        match lazy {
            Lazy::Numbered { source, next } => {
                let Some(element) = self.next_of(source)? else {
                    return Ok(None);
                };
                let Some(number) = next.get() else {
                    return Err(self.error(ErrorKind::Overflow, "count overflow"));
                };
                next.set(number.checked_add(1));
                Ok(Some(Value::tuple(vec![Value::Int(number), element])))
            }
            Lazy::Together { sources, strict } => {
                let mut row = Vec::with_capacity(sources.len());
                for (place, source) in sources.iter().enumerate() {
                    match self.next_of(source)? {
                        Some(element) => row.push(element),
                        None if *strict => return self.together(sources, place),
                        None => return Ok(None),
                    }
                }
                Ok((!row.is_empty()).then(|| Value::tuple(row)))
            }
            Lazy::Mapped { function, sources } => {
                let mut given = Vec::with_capacity(sources.len());
                for source in sources {
                    match self.next_of(source)? {
                        Some(element) => given.push(element),
                        None => return Ok(None),
                    }
                }
                // As CPython reads it: a function that raises
                // StopIteration ends the map, and what it gives is the
                // step it takes.
                match self.call(function, Arguments::new(given)) {
                    Ok(element) => Ok(Some(element)),
                    Err(e) if self.host().exhausted(&e.value) => Ok(None),
                    Err(e) => Err(e),
                }
            }
            Lazy::Chosen { test, source } => loop {
                let Some(element) = self.next_of(source)? else {
                    return Ok(None);
                };
                let said = match test {
                    // A predicate that raises StopIteration ends the
                    // filter, as it ends a map.
                    Some(test) => match self.call(test, Arguments::new(vec![element.clone()])) {
                        Ok(said) => said,
                        Err(e) if self.host().exhausted(&e.value) => return Ok(None),
                        Err(e) => return Err(e),
                    },
                    None => element.clone(),
                };
                if self.truth(&said)? {
                    return Ok(Some(element));
                }
            },
            Lazy::Backwards { list, left } => {
                let Some(elements) = list.borrow().clone() else {
                    return Ok(None);
                };
                let element = left
                    .get()
                    .checked_sub(1)
                    .and_then(|at| elements.borrow().get(at).cloned());
                match element {
                    Some(_) => left.set(left.get() - 1),
                    None => drop(list.borrow_mut().take()),
                }
                Ok(element)
            }
        }
    }

    /// The source at `place` of sources that have to run out together
    /// has no more: that is the end when the others have no more either,
    /// and a fault when one of them is shorter or longer.
    fn together(&mut self, sources: &[Value], place: usize) -> Result<Option<Value>, Exception> {
        if place > 0 {
            return Err(self.fault(Fault::Uneven {
                place,
                longer: false,
            }));
        }
        for (place, source) in sources.iter().enumerate().skip(1) {
            if self.next_of(source)?.is_some() {
                return Err(self.fault(Fault::Uneven {
                    place,
                    longer: true,
                }));
            }
        }
        Ok(None)
    }
}
