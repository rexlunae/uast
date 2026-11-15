//! The iterator `struct.iter_unpack` gives.

use crate::library::struct_format::StructFormat;
use std::cell::Cell;
use std::rc::Rc;
use uast_eval::{Class, Value};

/// A buffer read as a run of one format, a record at a time as it is
/// asked for: what is left is the bytes from `at`.
pub(crate) struct StructIter {
    pub format: Rc<StructFormat>,
    pub data: Rc<[u8]>,
    pub at: Cell<usize>,
    /// The `struct.error` class, raised as the module raises it.
    pub error: Rc<Class>,
}

impl StructIter {
    /// The next record, or `None` when the buffer is all read.
    pub(crate) fn next_record(&self) -> Option<Value> {
        let at = self.at.get();
        let end = at.checked_add(self.format.size)?;
        let chunk = self.data.get(at..end)?;
        self.at.set(end);
        // The buffer is a whole number of records, so each unpacks.
        crate::library::struct_module::unpack(&self.format, chunk, &self.error).ok()
    }
}
