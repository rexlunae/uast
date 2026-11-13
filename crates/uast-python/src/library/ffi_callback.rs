//! Synchronous C callbacks into the interpreter on its own thread.
use super::ffi_memory::FfiMemory;
use super::ffi_type::FfiType;
use libffi::{low, middle::Cif, raw};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;
use uast_eval::{Arguments, Exception, Interpreter, Value};

thread_local! {
    static ACTIVE: Cell<*mut Interpreter> = const { Cell::new(std::ptr::null_mut()) };
}

pub(crate) struct FfiCallback {
    cif: Cif,
    closure: *mut low::ffi_closure,
    pub code: low::CodePtr,
    pub function: Value,
    arguments: Vec<FfiType>,
    result: FfiType,
    error: std::cell::RefCell<Option<Exception>>,
    thread: std::thread::ThreadId,
    wrong_thread: std::sync::atomic::AtomicBool,
}

impl FfiCallback {
    pub fn new(
        arguments: Vec<FfiType>,
        result: FfiType,
        function: Value,
    ) -> Result<Rc<Self>, String> {
        let cif = Cif::try_new(arguments.iter().map(FfiType::abi), result.abi())
            .map_err(|e| format!("ctypes callback signature: {e:?}"))?;
        let (closure, code) =
            low::try_closure_alloc().ok_or("ctypes callback allocation failed")?;
        let callback = Rc::new(Self {
            cif,
            closure,
            code,
            function,
            arguments,
            result,
            error: Default::default(),
            thread: std::thread::current().id(),
            wrong_thread: Default::default(),
        });
        let status = unsafe {
            raw::ffi_prep_closure_loc(
                closure,
                callback.cif.as_raw_ptr(),
                Some(invoke),
                Rc::as_ptr(&callback).cast_mut().cast(),
                code.0,
            )
        };
        if status != raw::ffi_status_FFI_OK {
            return Err(format!("ctypes callback preparation: status {status}"));
        }
        Ok(callback)
    }

    pub fn take_error(&self) -> Option<Exception> {
        self.error.borrow_mut().take()
    }

    pub fn wrong_thread(&self) -> bool {
        self.wrong_thread
            .swap(false, std::sync::atomic::Ordering::Relaxed)
    }

    pub fn enter<T>(i: &mut Interpreter, run: impl FnOnce() -> T) -> T {
        ACTIVE.with(|active| {
            let previous = active.replace(i);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
            active.set(previous);
            match result {
                Ok(value) => value,
                Err(panic) => std::panic::resume_unwind(panic),
            }
        })
    }
}

impl Drop for FfiCallback {
    fn drop(&mut self) {
        unsafe {
            low::closure_free(self.closure);
        }
    }
}

unsafe extern "C" fn invoke(
    _cif: *mut low::ffi_cif,
    result: *mut c_void,
    arguments: *mut *mut c_void,
    userdata: *mut c_void,
) {
    let callback = unsafe { &*userdata.cast::<FfiCallback>() };
    let result_ptr = result.cast::<u8>();
    let (size, _) = callback.result.layout().unwrap_or((0, 1));
    // Always initialize the C result, including on a Python exception.
    if size != 0 {
        unsafe {
            std::ptr::write_bytes(result_ptr, 0, size);
        }
    }
    if std::thread::current().id() != callback.thread {
        callback
            .wrong_thread
            .store(true, std::sync::atomic::Ordering::Relaxed);
        return;
    }
    ACTIVE.with(|active| {
        let pointer = active.get();
        if pointer.is_null() {
            callback
                .wrong_thread
                .store(true, std::sync::atomic::Ordering::Relaxed);
            return;
        }
        // Only a synchronous callback made while this interpreter is in C
        // may re-enter it. All arguments are copied out of libffi's frame.
        let i = unsafe { &mut *pointer };
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut values = Vec::new();
            for (n, ty) in callback.arguments.iter().enumerate() {
                let (size, align) = ty
                    .layout()
                    .map_err(|e| i.error(uast_eval::ErrorKind::Type, &e))?;
                let memory = FfiMemory::new(size, align)
                    .map_err(|e| i.error(uast_eval::ErrorKind::Value, &e))?;
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        (*arguments.add(n)).cast::<u8>(),
                        memory.pointer.as_ptr(),
                        size,
                    );
                }
                values.push(memory.value(i));
            }
            let value = i.call(&callback.function, Arguments::new(values))?;
            if size != 0 {
                let memory = value.opaque::<FfiMemory>().ok_or_else(|| {
                    i.error(
                        uast_eval::ErrorKind::Type,
                        "ctypes callback returned no C storage",
                    )
                })?;
                let source = memory
                    .at(0, size)
                    .map_err(|e| i.error(uast_eval::ErrorKind::Value, &e))?;
                unsafe {
                    std::ptr::copy_nonoverlapping(source, result_ptr, size);
                }
            }
            Ok(())
        }))
        .unwrap_or_else(|_| {
            Err(i.error(uast_eval::ErrorKind::Runtime, "panic in ctypes callback"))
        });
        if let Err(error) = run {
            callback.error.replace(Some(error));
        }
    });
}
