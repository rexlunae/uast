//! Storage shared by ctypes objects and views into them.
use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;
use uast_eval::Value;

pub(crate) struct FfiMemory {
    pub pointer: NonNull<u8>,
    pub size: usize,
    layout: Option<Layout>,
    pub keep: Rc<RefCell<Vec<Value>>>,
}

impl FfiMemory {
    pub fn owns_storage(&self) -> bool {
        self.layout.is_some()
    }
    pub fn new(size: usize, align: usize) -> Result<Rc<Self>, String> {
        let layout = Layout::from_size_align(size.max(16), align.max(16))
            .map_err(|_| "ctypes allocation is too large")?;
        // Aligned, zeroed storage, kept alive by every view and argument.
        let pointer =
            NonNull::new(unsafe { alloc_zeroed(layout) }).ok_or("ctypes allocation failed")?;
        Ok(Rc::new(Self {
            pointer,
            size,
            layout: Some(layout),
            keep: Rc::default(),
        }))
    }

    /// The caller establishes that the address is valid for `size` bytes.
    pub unsafe fn borrowed(
        pointer: *mut u8,
        size: usize,
        owner: Value,
    ) -> Result<Rc<Self>, String> {
        let pointer = NonNull::new(pointer).ok_or("NULL pointer access")?;
        Ok(Rc::new(Self {
            pointer,
            size,
            layout: None,
            keep: Rc::new(RefCell::new(vec![owner])),
        }))
    }

    pub fn at(&self, offset: usize, size: usize) -> Result<*mut u8, String> {
        if offset.checked_add(size).is_none_or(|end| end > self.size) {
            return Err("ctypes memory access is outside the object".into());
        }
        Ok(unsafe { self.pointer.as_ptr().add(offset) })
    }

    pub fn value(self: Rc<Self>, i: &mut uast_eval::Interpreter) -> Value {
        if let Some(host) = i.host_as::<super::PythonHost>() {
            host.ffi_allocations.register(&self);
        }
        i.watch(&Value::List(self.keep.clone()));
        let value = Value::Opaque(self);
        i.watch(&value);
        value
    }
}

impl Drop for FfiMemory {
    fn drop(&mut self) {
        if let Some(layout) = self.layout {
            unsafe {
                dealloc(self.pointer.as_ptr(), layout);
            }
        }
    }
}
