//! The C library functions that Rust's own runtime relies on, by their
//! standard prototypes. A call to one of them that the input declares
//! nowhere is declared with that prototype rather than as its calls use it:
//! rustc refuses a declaration of one of these whose signature differs in
//! argument count, C variadics or a missing result
//! (`invalid_runtime_symbol_definitions`), as `close(fd);` with its result
//! discarded, or `open(path, flags)` without C's `...`, would be.
#[allow(unused_imports)]
use super::*;

/// The prototype of the runtime function `name` (for the LP64 targets the
/// lowering is for), as the declaration of a function first called at
/// `at`; none for any other name.
pub(crate) fn runtime_prototype(name: &str, at: (usize, Span)) -> Option<ExternUse> {
    let pointer = || CType::Pointer(Box::new(CType::Void));
    let text = || CType::Pointer(Box::new(CType::CHAR));
    let (parameters, variadic, ret) = match name {
        "memcpy" | "memmove" => (vec![pointer(), pointer(), CType::SIZE_T], false, pointer()),
        "memset" => (vec![pointer(), CType::INT, CType::SIZE_T], false, pointer()),
        "memcmp" | "bcmp" => (vec![pointer(), pointer(), CType::SIZE_T], false, CType::INT),
        "strlen" => (vec![text()], false, CType::SIZE_T),
        "open" => (vec![text(), CType::INT], true, CType::INT),
        "read" | "write" => (
            vec![CType::INT, pointer(), CType::SIZE_T],
            false,
            CType::PTRDIFF_T,
        ),
        "close" => (vec![CType::INT], false, CType::INT),
        "malloc" => (vec![CType::SIZE_T], false, pointer()),
        "realloc" => (vec![pointer(), CType::SIZE_T], false, pointer()),
        "free" => (vec![pointer()], false, CType::Void),
        // It does not return; a call of it ends the program.
        "exit" => (vec![CType::INT], false, CType::Void),
        _ => return None,
    };
    Some(ExternUse {
        parameters,
        variadic,
        ret: Some(ret),
        mixed: false,
        at,
    })
}
