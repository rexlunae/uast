//! Where `finditer` is in what it searches.

use crate::library::bytes_methods::is_buffer;
use crate::library::helpers::Outcome;
use crate::library::py_pattern::PyPattern;
use crate::library::re_module::{byte_of, chars_before, make, spans_at, subject_of, whole};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use uast_eval::{Exception, Interpreter, Value};

/// A pattern going through one subject, a match at a time: the iterator
/// `finditer` gives. Nothing is searched before a match is asked for, so
/// a buffer that can change (a bytearray, a view) is searched as it is
/// at each step, from where the match before ended.
pub(crate) struct PyScanner {
    pattern: Rc<PyPattern>,
    /// What is searched, as it was given.
    pub subject: Value,
    /// Whether `subject` is a buffer that can change, read anew at each
    /// step.
    live: bool,
    /// The subject's text as it was last read.
    text: RefCell<Rc<str>>,
    /// Where the search started and where it ends (`pos`, `endpos`), in
    /// bytes of `text`.
    pos: Cell<usize>,
    endpos: Cell<usize>,
    /// Where the next match is looked for, in bytes of `text`; `None`
    /// once there are no more.
    next: Cell<Option<usize>>,
}

impl PyScanner {
    /// A scanner of `pattern` over `subject`, whose text is `text` now,
    /// between the bytes `pos` and `endpos` of it.
    pub(crate) fn new(
        pattern: Rc<PyPattern>,
        subject: Value,
        text: Rc<str>,
        pos: usize,
        endpos: usize,
    ) -> Self {
        Self {
            pattern,
            live: is_buffer(&subject),
            subject,
            text: RefCell::new(text),
            pos: Cell::new(pos),
            endpos: Cell::new(endpos),
            next: Cell::new(Some(pos)),
        }
    }

    /// The text to search now. A buffer that can change is read again,
    /// which takes as long as the buffer is; where it holds something
    /// else than before, the places kept are those of the same
    /// characters in what it holds now.
    fn read(&self, i: &mut Interpreter) -> Result<Rc<str>, Exception> {
        if !self.live {
            return Ok(self.text.borrow().clone());
        }
        let now = subject_of(i, &self.pattern, &self.subject)?;
        let before = self.text.replace(now.clone());
        if *before != *now {
            let moved = |place: usize| byte_of(&now, chars_before(&before, place));
            self.pos.set(moved(self.pos.get()));
            self.endpos.set(moved(self.endpos.get()));
            self.next.set(self.next.get().map(moved));
        }
        Ok(now)
    }

    /// The next match, or `None` when there are no more.
    pub(crate) fn step(&self, i: &mut Interpreter) -> Result<Option<Value>, Exception> {
        if self.next.get().is_none() {
            return Ok(None);
        }
        let text = self.read(i)?;
        let Some(start) = self.next.get() else {
            return Ok(None);
        };
        let (pos, endpos) = (self.pos.get(), self.endpos.get());
        let haystack = &text[..endpos];
        let Some(spans) = spans_at(i, &self.pattern.regex, haystack, start)? else {
            self.next.set(None);
            return Ok(None);
        };
        let (from, to) = whole(&spans);
        self.next.set(match to > from {
            true => Some(to),
            // Step past an empty match by one character.
            false => haystack[to..].chars().next().map(|c| to + c.len_utf8()),
        });
        let found = make(&self.pattern, &self.subject, &text, spans, pos, endpos);
        Ok(Some(found))
    }

    /// The next match as `next()` gives it: `StopIteration` when there
    /// are no more.
    pub(crate) fn next(&self, i: &mut Interpreter) -> Outcome {
        match self.step(i)? {
            Some(found) => Ok(found),
            None => Err(crate::library::builtins::raise(i, "StopIteration", vec![])),
        }
    }
}
