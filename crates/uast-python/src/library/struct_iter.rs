//! The iterator `struct.iter_unpack` gives.

use crate::library::bytes_methods::is_buffer;
use crate::library::exports::{export, unexport};
use crate::library::struct_format::StructFormat;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use uast_eval::{Class, Value};

/// A buffer read as a run of one format, a record at a time as it is
/// asked for: what is left is the bytes from `at`. While records are
/// left it holds the bytes of the buffer they are read from, as CPython's
/// does, so that a bytearray may not change its size and a view may not
/// be released meanwhile.
pub(crate) struct StructIter {
    format: Rc<StructFormat>,
    data: Rc<[u8]>,
    at: Cell<usize>,
    /// The `struct.error` class, raised as the module raises it.
    error: Rc<Class>,
    /// The buffer held, until the records run out or this is freed.
    held: RefCell<Option<Value>>,
}

impl StructIter {
    /// The records of `format` in `data`, the bytes `buffer` holds now.
    pub(crate) fn new(
        format: Rc<StructFormat>,
        data: Rc<[u8]>,
        buffer: Value,
        error: Rc<Class>,
    ) -> StructIter {
        let held = is_buffer(&buffer).then(|| {
            export(&buffer);
            buffer
        });
        StructIter {
            format,
            data,
            at: Cell::new(0),
            error,
            held: RefCell::new(held),
        }
    }

    /// The next record, or `None` when the buffer is all read, which lets
    /// go of it.
    pub(crate) fn next_record(&self) -> Option<Value> {
        let at = self.at.get();
        let chunk = at
            .checked_add(self.format.size)
            .and_then(|end| Some((end, self.data.get(at..end)?)));
        let Some((end, chunk)) = chunk else {
            self.let_go();
            return None;
        };
        self.at.set(end);
        // The buffer is a whole number of records, so each unpacks.
        crate::library::struct_module::unpack(&self.format, chunk, &self.error).ok()
    }

    /// The buffer held now, if any, which the collector follows.
    pub(crate) fn buffer(&self) -> Option<Value> {
        self.held.try_borrow().ok().and_then(|held| held.clone())
    }

    /// Lets go of the buffer held, if any.
    fn let_go(&self) {
        let held = self
            .held
            .try_borrow_mut()
            .ok()
            .and_then(|mut held| held.take());
        if let Some(buffer) = held {
            unexport(&buffer);
        }
    }
}

/// An iterator freed before it ran out lets go of what it held.
impl Drop for StructIter {
    fn drop(&mut self) {
        self.let_go();
    }
}
