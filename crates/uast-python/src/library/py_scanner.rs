//! Where `finditer` is in what it searches.

use crate::library::bytes_methods::{buffer_changes, bytes_like, is_buffer};
use crate::library::helpers::Outcome;
use crate::library::py_pattern::PyPattern;
use crate::library::re_module::{byte_of, chars_before, latin1, make, spans_at, subject_of, whole};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use uast_eval::{Exception, Interpreter, Value};

/// A pattern going through one subject, a match at a time: the iterator
/// `finditer` gives. Nothing is searched before a match is asked for, so
/// a buffer that can change (a bytearray, a view) is searched as it is
/// at each step, from where the match before ended. Once there are no
/// more matches it lets go of what it searched.
pub(crate) struct PyScanner {
    pattern: Rc<PyPattern>,
    /// What is searched, as it was given, while there may be more
    /// matches in it.
    subject: RefCell<Option<Value>>,
    /// Whether the subject is a buffer that can change, read anew at
    /// each step.
    live: bool,
    /// The subject's text as it was last read. The matches of a subject
    /// that has not changed share it.
    text: RefCell<Rc<str>>,
    /// How many times a subject that counts its changes had been changed
    /// when `text` was read.
    changes: Cell<Option<i128>>,
    /// Where the search started and where it ends (`pos`, `endpos`), in
    /// bytes of `text`.
    pos: Cell<usize>,
    endpos: Cell<usize>,
    /// Where the next match is looked for, in bytes of `text`.
    next: Cell<usize>,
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
            changes: Cell::new(buffer_changes(&subject)),
            subject: RefCell::new(Some(subject)),
            text: RefCell::new(text),
            pos: Cell::new(pos),
            endpos: Cell::new(endpos),
            next: Cell::new(pos),
        }
    }

    /// What it has yet to look for matches in: nothing once there are no
    /// more.
    pub(crate) fn subject(&self) -> Option<Value> {
        self.subject.borrow().clone()
    }

    /// The text of `subject` to search now. A buffer that can change and
    /// has been changed since it was read, or that does not count its
    /// changes, is read again, which takes as long as the buffer is. One
    /// that holds what it held is the text kept; where it holds
    /// something else, the places kept are those of the same characters
    /// in what it holds now.
    fn read(&self, i: &mut Interpreter, subject: &Value) -> Result<Rc<str>, Exception> {
        let before = self.text.borrow().clone();
        if !self.live {
            return Ok(before);
        }
        let changes = buffer_changes(subject);
        if changes.is_some() && changes == self.changes.get() {
            return Ok(before);
        }
        let Some(bytes) = bytes_like(i, subject)? else {
            return subject_of(i, &self.pattern, subject);
        };
        self.changes.set(changes);
        // The text has a character for each byte, so it is as long as
        // the bytes only where each character is one byte of it.
        let same = match before.len() == bytes.len() {
            true => before.as_bytes() == &*bytes,
            false => before
                .chars()
                .map(u32::from)
                .eq(bytes.iter().map(|&b| u32::from(b))),
        };
        if same {
            return Ok(before);
        }
        let now: Rc<str> = latin1(&bytes).into();
        let moved = |place: usize| byte_of(&now, chars_before(&before, place));
        self.pos.set(moved(self.pos.get()));
        self.endpos.set(moved(self.endpos.get()));
        self.next.set(moved(self.next.get()));
        self.text.replace(now.clone());
        Ok(now)
    }

    /// The next match, or `None` when there are no more.
    pub(crate) fn step(&self, i: &mut Interpreter) -> Result<Option<Value>, Exception> {
        let Some(subject) = self.subject() else {
            return Ok(None);
        };
        let text = self.read(i, &subject)?;
        let (pos, endpos, start) = (self.pos.get(), self.endpos.get(), self.next.get());
        let haystack = &text[..endpos];
        let Some(spans) = spans_at(i, &self.pattern.regex, haystack, start)? else {
            self.spent();
            return Ok(None);
        };
        let (from, to) = whole(&spans);
        match to > from {
            true => self.next.set(to),
            // Step past an empty match by one character; one at the end
            // is the last.
            false => match haystack[to..].chars().next() {
                Some(c) => self.next.set(to + c.len_utf8()),
                None => self.spent(),
            },
        }
        let found = make(&self.pattern, &subject, &text, spans, pos, endpos);
        Ok(Some(found))
    }

    /// There are no more matches: what was searched is let go of.
    fn spent(&self) {
        self.subject.take();
        self.text.replace(Rc::from(""));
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
