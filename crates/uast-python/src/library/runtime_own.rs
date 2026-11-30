//! The modules that are this interpreter's own.

/// Whether the module `name` is one of this interpreter's own, which
/// CPython has none of: a helper the library here is written with (the
/// Python side of a built-in, the native side of a module). No finder in
/// `sys.meta_path` has a say over it, as none has over what CPython does
/// in C: the host finds it, and what it imports while it loads, itself.
pub(crate) fn runtime_own(name: &str) -> bool {
    matches!(
        name,
        "_argparse_class"
            | "_ast_tree"
            | "_bytearray"
            | "_cindex"
            | "_gc"
            | "_import_finders"
            | "_memoryview"
            | "_native_ffi"
            | "_os_scandir"
            | "_os_walk"
            | "_sequence_iteration"
            | "_types"
            | "_xmlparse"
            | "_zlib"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_helper_is_the_interpreters_own_and_a_cpython_module_is_not() {
        assert!(runtime_own("_sequence_iteration"));
        assert!(runtime_own("_import_finders"));
        assert!(!runtime_own("_collections"));
        assert!(!runtime_own("os"));
    }
}
