//! Where `finditer` is in what it searches.

use crate::library::bytes_methods::{buffer_stamp, bytes_like, is_buffer};
use crate::library::exception_class::ExceptionClass;
use crate::library::exports::{export, unexport};
use crate::library::helpers::Outcome;
use crate::library::py_pattern::PyPattern;
use crate::library::re_module::{
    byte_of, chars_before, latin1, make, next_spans, subject_of, whole,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use uast_eval::{Exception, Interpreter, Value};

/// A pattern going through one subject, a match at a time: the iterator
/// `finditer` gives. Nothing is searched before a match is asked for, so
/// a buffer that can change (a bytearray, a view) is searched as it is
/// at each step, from where the match before ended. Until there are no
/// more matches, or it is freed, it holds the buffer's bytes, as
/// CPython's does: the buffer may not change its size meanwhile, nor a
/// view be released. Then it lets go of what it searched.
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
    /// Which state a subject that keeps a stamp of it was in when `text`
    /// was read.
    stamp: Cell<Option<u64>>,
    /// Where the search started and where it ends (`pos`, `endpos`), in
    /// bytes of `text`.
    pos: Cell<usize>,
    endpos: Cell<usize>,
    /// Where the next match is looked for, in bytes of `text`.
    next: Cell<usize>,
    /// Whether the match before was empty, so that the next may not be
    /// empty where it is looked for.
    after_empty: Cell<bool>,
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
        let live = is_buffer(&subject);
        if live {
            export(&subject);
        }
        Self {
            pattern,
            live,
            stamp: Cell::new(buffer_stamp(&subject)),
            subject: RefCell::new(Some(subject)),
            text: RefCell::new(text),
            pos: Cell::new(pos),
            endpos: Cell::new(endpos),
            next: Cell::new(pos),
            after_empty: Cell::new(false),
        }
    }

    /// What it has yet to look for matches in: nothing once there are no
    /// more.
    pub(crate) fn subject(&self) -> Option<Value> {
        self.subject.borrow().clone()
    }

    /// The text of `subject` to search now. A buffer that can change and
    /// has been changed since it was read, or that keeps no stamp of the
    /// state it is in, is read again, which takes as long as the buffer
    /// is. One that holds what it held is the text kept; where it holds
    /// something else, the places kept are those of the same characters
    /// in what it holds now.
    fn read(&self, i: &mut Interpreter, subject: &Value) -> Result<Rc<str>, Exception> {
        let before = self.text.borrow().clone();
        if !self.live {
            return Ok(before);
        }
        let stamp = buffer_stamp(subject);
        if stamp.is_some() && stamp == self.stamp.get() {
            return Ok(before);
        }
        let Some(bytes) = bytes_like(i, subject)? else {
            return subject_of(i, &self.pattern, subject);
        };
        self.stamp.set(stamp);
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
        let after_empty = self.after_empty.get();
        let Some(spans) = next_spans(i, &self.pattern.regex, haystack, start, after_empty)? else {
            self.spent();
            return Ok(None);
        };
        let (from, to) = whole(&spans);
        self.next.set(to);
        self.after_empty.set(to == from);
        let found = make(&self.pattern, &subject, &text, spans, pos, endpos);
        Ok(Some(found))
    }

    /// There are no more matches: what was searched is let go of.
    fn spent(&self) {
        self.let_go();
        self.text.replace(Rc::from(""));
    }

    /// Lets go of the subject, and of its bytes when it held them.
    fn let_go(&self) {
        let subject = self
            .subject
            .try_borrow_mut()
            .ok()
            .and_then(|mut subject| subject.take());
        if let Some(subject) = subject
            && self.live
        {
            unexport(&subject);
        }
    }

    /// The next match as `next()` gives it: `StopIteration` when there
    /// are no more.
    pub(crate) fn next(&self, i: &mut Interpreter) -> Outcome {
        match self.step(i)? {
            Some(found) => Ok(found),
            None => Err(crate::library::builtins::raise(
                i,
                ExceptionClass::StopIteration,
                vec![],
            )),
        }
    }
}

/// A search freed before it ran out lets go of the bytes it held.
impl Drop for PyScanner {
    fn drop(&mut self) {
        self.let_go();
    }
}
