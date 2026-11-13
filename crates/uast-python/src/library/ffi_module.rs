//! The C ABI primitive operations behind the frozen ctypes module.
use super::ffi_callback::FfiCallback;
use super::ffi_directory::FfiDirectory;
use super::ffi_memory::FfiMemory;
use super::ffi_type::FfiType;
use super::helpers::{arg, fail, integer, native, opt, text};
use super::modules::{module_of, with_environment};
use libffi::{low, middle::Cif};
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use uast_eval::{ErrorKind, Exception, Interpreter, Map, Value};

fn checked<T>(i: &mut Interpreter, result: Result<T, String>) -> Result<T, Exception> {
    result.map_err(|e| fail(i, ErrorKind::Value, e))
}

fn memory<'a>(i: &mut Interpreter, value: &'a Value) -> Result<&'a FfiMemory, Exception> {
    value
        .opaque()
        .ok_or_else(|| fail(i, ErrorKind::Type, "expected ctypes storage"))
}

fn usize_arg(i: &mut Interpreter, v: &Value) -> Result<usize, Exception> {
    let n = integer(i, v)?;
    usize::try_from(n).map_err(|_| fail(i, ErrorKind::Value, "ctypes size or address out of range"))
}

fn managed_range(i: &mut Interpreter, address: usize, size: usize) -> Option<Rc<FfiMemory>> {
    i.host_as::<super::PythonHost>()?
        .ffi_allocations
        .range(address, size)
}

fn allow_raw(i: &mut Interpreter) -> Result<bool, Exception> {
    with_environment(i, |e| e.native_libraries())
}

fn denied_address(i: &mut Interpreter) -> Exception {
    fail(
        i,
        ErrorKind::Os,
        "raw process memory cannot be accessed in this environment",
    )
}

fn memory_at(
    i: &mut Interpreter,
    value: &Value,
    offset: usize,
    size: usize,
) -> Result<*mut u8, Exception> {
    let pointer = memory(i, value)?
        .at(offset, size)
        .map_err(|e| fail(i, ErrorKind::Value, e))?;
    if !allow_raw(i)? && managed_range(i, pointer as usize, size).is_none() {
        return Err(denied_address(i));
    }
    Ok(pointer)
}

pub(crate) fn module() -> Map {
    module_of(
        "_native_ffi",
        vec![
            (
                "register_finalizer",
                native("register_finalizer", |i, a| {
                    let value = arg(i, &a, 0, "object")?;
                    if let Some(host) = i.host_as::<super::PythonHost>() {
                        host.ffi_finalizers.register(&value);
                    }
                    Ok(Value::None)
                }),
            ),
            (
                "pointer_size",
                Value::Int(std::mem::size_of::<usize>() as i128),
            ),
            (
                "long_size",
                Value::Int(std::mem::size_of::<std::ffi::c_long>() as i128),
            ),
            (
                "layout",
                native("layout", |i, a| {
                    let spec = arg(i, &a, 0, "type")?;
                    let ty = checked(i, FfiType::parse(&spec))?;
                    let (size, align) = checked(i, ty.layout())?;
                    Ok(Value::tuple(vec![
                        Value::Int(size as i128),
                        Value::Int(align as i128),
                    ]))
                }),
            ),
            (
                "allocate",
                native("allocate", |i, a| {
                    let size = arg(i, &a, 0, "size")?;
                    let size = usize_arg(i, &size)?;
                    Ok(checked(i, FfiMemory::new(size, 16))?.value(i))
                }),
            ),
            (
                "owns_storage",
                native("owns_storage", |i, a| {
                    let value = arg(i, &a, 0, "memory")?;
                    Ok(Value::Bool(memory(i, &value)?.owns_storage()))
                }),
            ),
            (
                "address",
                native("address", |i, a| {
                    let v = arg(i, &a, 0, "memory")?;
                    Ok(Value::Int(memory(i, &v)?.pointer.as_ptr() as usize as i128))
                }),
            ),
            (
                "view",
                native("view", |i, a| {
                    let address = arg(i, &a, 0, "address")?;
                    let address = usize_arg(i, &address)?;
                    let size = arg(i, &a, 1, "size")?;
                    let size = usize_arg(i, &size)?;
                    let owner = arg(i, &a, 2, "owner")?;
                    let managed = managed_range(i, address, size);
                    if managed.is_none() && !allow_raw(i)? {
                        return Err(denied_address(i));
                    }
                    // The registry's allocation establishes lifetime and
                    // bounds, regardless of the claimed Python owner.
                    let base =
                        managed.map_or_else(|| owner.clone(), |memory| Value::Opaque(memory));
                    let view = checked(i, unsafe {
                        FfiMemory::borrowed(address as *mut u8, size, base)
                    })?;
                    i.watch(&owner);
                    view.keep.borrow_mut().push(owner);
                    Ok(view.value(i))
                }),
            ),
            (
                "read",
                native("read", |i, a| {
                    let v = arg(i, &a, 0, "memory")?;
                    let offset = arg(i, &a, 1, "offset")?;
                    let offset = usize_arg(i, &offset)?;
                    let size = arg(i, &a, 2, "size")?;
                    let size = usize_arg(i, &size)?;
                    let ptr = memory_at(i, &v, offset, size)?;
                    Ok(Value::bytes(unsafe {
                        std::slice::from_raw_parts(ptr, size)
                    }))
                }),
            ),
            (
                "write",
                native("write", |i, a| {
                    let v = arg(i, &a, 0, "memory")?;
                    let offset = arg(i, &a, 1, "offset")?;
                    let offset = usize_arg(i, &offset)?;
                    let data = arg(i, &a, 2, "data")?;
                    let Value::Bytes(bytes) = data else {
                        return Err(fail(i, ErrorKind::Type, "expected bytes"));
                    };
                    let ptr = memory_at(i, &v, offset, bytes.len())?;
                    unsafe {
                        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
                    }
                    Ok(Value::None)
                }),
            ),
            (
                "keep",
                native("keep", |i, a| {
                    let v = arg(i, &a, 0, "memory")?;
                    let owner = arg(i, &a, 1, "owner")?;
                    let fallback = opt(&a, 2, "fallback").unwrap_or_else(|| v.clone());
                    let target = memory(i, &v)?;
                    let root = managed_range(i, target.pointer.as_ptr() as usize, target.size);
                    if let Some(root) = &root
                        && let Some(source) = owner.opaque::<FfiMemory>()
                        && let Some(source_root) =
                            managed_range(i, source.pointer.as_ptr() as usize, source.size)
                        && Rc::ptr_eq(root, &source_root)
                    {
                        return Ok(Value::None);
                    }
                    i.watch(&owner);
                    // Data assigned through a temporary structure, array or
                    // pointer view belongs to the allocation holding the
                    // destination, not that view's lifetime. Unmanaged
                    // destinations fall back to the caller's root object.
                    match root {
                        Some(root) => root.keep.borrow_mut().push(owner),
                        None => {
                            i.watch(&fallback);
                            memory(i, &fallback)?.keep.borrow_mut().push(owner)
                        }
                    }
                    Ok(Value::None)
                }),
            ),
            (
                "string",
                native("string", |i, a| {
                    let address = arg(i, &a, 0, "address")?;
                    let address = usize_arg(i, &address)?;
                    if address == 0 {
                        return Ok(Value::None);
                    }
                    if let Some(memory) = managed_range(i, address, 1) {
                        let offset = address - memory.pointer.as_ptr() as usize;
                        let bytes = unsafe {
                            std::slice::from_raw_parts(address as *const u8, memory.size - offset)
                        };
                        let end = bytes.iter().position(|&b| b == 0).ok_or_else(|| {
                            fail(
                                i,
                                ErrorKind::Value,
                                "C string has no terminator inside its allocation",
                            )
                        })?;
                        return Ok(Value::bytes(&bytes[..end]));
                    }
                    if !allow_raw(i)? {
                        return Err(denied_address(i));
                    }
                    Ok(Value::bytes(unsafe {
                        CStr::from_ptr(address as *const std::ffi::c_char).to_bytes()
                    }))
                }),
            ),
            (
                "object_address",
                native("object_address", |i, a| {
                    let v = arg(i, &a, 0, "object")?;
                    let object = Rc::new(v);
                    let address = match i.host_as::<super::PythonHost>() {
                        Some(host) => host.ffi_allocations.register_object(&object),
                        None => {
                            return Err(fail(i, ErrorKind::Runtime, "ctypes needs a Python host"));
                        }
                    };
                    let owner = Value::Opaque(object);
                    Ok(Value::tuple(vec![Value::Int(address as i128), owner]))
                }),
            ),
            (
                "object",
                native("object", |i, a| {
                    let address = arg(i, &a, 0, "address")?;
                    let address = usize_arg(i, &address)?;
                    if address == 0 {
                        return Err(fail(i, ErrorKind::Value, "PyObject is NULL"));
                    }
                    if let Some(value) = i
                        .host_as::<super::PythonHost>()
                        .and_then(|host| host.ffi_allocations.object(address))
                    {
                        return Ok((*value).clone());
                    }
                    if !allow_raw(i)? {
                        return Err(denied_address(i));
                    }
                    Ok(unsafe { (&*(address as *const Value)).clone() })
                }),
            ),
            (
                "library",
                native("library", |i, a| {
                    let name = arg(i, &a, 0, "name")?;
                    let name = text(i, &name)?;
                    let allowed = with_environment(i, |e| e.native_libraries())?;
                    if !allowed {
                        return Err(fail(
                            i,
                            ErrorKind::Os,
                            "native libraries cannot run in this environment: their file accesses cannot be mapped or recorded",
                        ));
                    }
                    // The caller chose this library explicitly, just as for ctypes.
                    let (dir, dedicated) =
                        with_environment(i, |e| (e.current_dir(), e.native_directory_isolation()))?;
                    let _directory = FfiDirectory::enter(&dir, dedicated)
                        .map_err(|e| fail(i, ErrorKind::Os, e.to_string()))?;
                    let library = unsafe { libloading::Library::new(&*name) }
                        .map_err(|e| fail(i, ErrorKind::Os, e.to_string()))?;
                    Ok(Value::Opaque(Rc::new(library)))
                }),
            ),
            (
                "symbol",
                native("symbol", |i, a| {
                    let lib = arg(i, &a, 0, "library")?;
                    let name = arg(i, &a, 1, "name")?;
                    let name = text(i, &name)?;
                    let library = lib
                        .opaque::<libloading::Library>()
                        .ok_or_else(|| fail(i, ErrorKind::Type, "expected a native library"))?;
                    let address = unsafe { library.get::<unsafe extern "C" fn()>(name.as_bytes()) }
                        .map_err(|e| fail(i, ErrorKind::Attribute, e.to_string()))?;
                    Ok(Value::Int(*address as usize as i128))
                }),
            ),
            (
                "call",
                native("call", |i, a| {
                    if !with_environment(i, |e| e.native_libraries())? {
                        return Err(fail(
                            i,
                            ErrorKind::Os,
                            "native calls cannot run in this environment",
                        ));
                    }
                    finalize(i, false)?;
                    let address = arg(i, &a, 0, "address")?;
                    let address = usize_arg(i, &address)?;
                    if address == 0 {
                        return Err(fail(i, ErrorKind::Value, "NULL function pointer"));
                    }
                    let result = arg(i, &a, 1, "result")?;
                    let result = checked(i, FfiType::parse(&result))?;
                    let specs = arg(i, &a, 2, "arguments")?;
                    let specs = i.elements(&specs)?;
                    let types = checked(
                        i,
                        specs
                            .iter()
                            .map(FfiType::parse)
                            .collect::<Result<Vec<_>, _>>(),
                    )?;
                    let values = arg(i, &a, 3, "values")?;
                    let values = i.elements(&values)?;
                    if types.len() != values.len() {
                        return Err(fail(i, ErrorKind::Type, "C argument count mismatch"));
                    }
                    let mut pointers = Vec::new();
                    for (v, ty) in values.iter().zip(&types) {
                        let (size, _) = checked(i, ty.layout())?;
                        pointers.push(
                            memory(i, v)?
                                .at(0, size)
                                .map_err(|e| fail(i, ErrorKind::Value, e))?
                                .cast::<c_void>(),
                        );
                    }
                    let cif = Cif::try_new(types.iter().map(FfiType::abi), result.abi())
                        .map_err(|e| fail(i, ErrorKind::Type, format!("C signature: {e:?}")))?;
                    let (size, align) = checked(i, result.layout())?;
                    let buffer = checked(i, FfiMemory::new(size, align))?;
                    let (dir, dedicated) =
                        with_environment(i, |e| (e.current_dir(), e.native_directory_isolation()))?;
                    let _directory = FfiDirectory::enter(&dir, dedicated)
                        .map_err(|e| fail(i, ErrorKind::Os, e.to_string()))?;
                    FfiCallback::enter(i, || unsafe {
                        low::call_return_into(
                            cif.as_raw_ptr(),
                            low::CodePtr(address as *mut c_void),
                            pointers.as_mut_ptr(),
                            buffer.pointer.as_ptr().cast(),
                        );
                    });
                    Ok(buffer.value(i))
                }),
            ),
            (
                "callback",
                native("callback", |i, a| {
                    let result = arg(i, &a, 0, "result")?;
                    let result = checked(i, FfiType::parse(&result))?;
                    let specs = arg(i, &a, 1, "arguments")?;
                    let specs = i.elements(&specs)?;
                    let types = checked(
                        i,
                        specs
                            .iter()
                            .map(FfiType::parse)
                            .collect::<Result<Vec<_>, _>>(),
                    )?;
                    let function = arg(i, &a, 2, "function")?;
                    let callback = checked(i, FfiCallback::new(types, result, function))?;
                    Ok(Value::tuple(vec![
                        Value::Int(callback.code.0 as usize as i128),
                        Value::Opaque(callback),
                    ]))
                }),
            ),
            (
                "check_callback",
                native("check_callback", |i, a| {
                    let v = arg(i, &a, 0, "callback")?;
                    let callback = v
                        .opaque::<FfiCallback>()
                        .ok_or_else(|| fail(i, ErrorKind::Type, "expected C callback"))?;
                    if callback.wrong_thread() {
                        return Err(fail(
                            i,
                            ErrorKind::Runtime,
                            "ctypes callbacks require the interpreter's own thread",
                        ));
                    }
                    match callback.take_error() {
                        Some(e) => Err(e),
                        None => Ok(Value::None),
                    }
                }),
            ),
        ],
    )
}

/// Destroy wrappers on the interpreter thread while their modules and
/// libraries are still alive. Registered wrappers are never finalized twice.
pub(crate) fn finalize(i: &mut Interpreter, all: bool) -> Result<(), Exception> {
    let values = match i.host_as::<super::PythonHost>() {
        Some(host) if !host.ffi_finalizers.running => {
            host.ffi_finalizers.running = true;
            host.ffi_finalizers.ready(all)
        }
        _ => return Ok(()),
    };
    let mut error = None;
    for value in values {
        let result = i
            .member(&value, "__del__")
            .and_then(|f| i.call(&f, Default::default()));
        if let Err(e) = result {
            error.get_or_insert(e);
        }
    }
    if let Some(host) = i.host_as::<super::PythonHost>() {
        host.ffi_finalizers.running = false;
    }
    match error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
