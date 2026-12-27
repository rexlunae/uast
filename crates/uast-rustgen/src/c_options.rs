/// How C translation units are compiled ([`crate::compile_c_set_crate_with`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct COptions {
    /// Take a function or value the input uses but declares nowhere as the
    /// system's, from a header the input does not have, instead of
    /// stopping: a function is called through `extern "C"` with the
    /// signature its calls give it, and a value is the system's constant of
    /// that name, kept by name and reached through the crate's `sys`
    /// module. Meant for a codebase read with only the files it holds
    /// (`uast_preprocessor::Config::keep_missing_includes`).
    pub externs_from_use: bool,
    /// The input is one or more translation units of a program whose other
    /// units are lowered separately and merged: a global the input declares
    /// with `extern` but does not define is another unit's, emitted as an
    /// external declaration for the merge to reconcile with its definition,
    /// instead of stopping.
    pub separate_units: bool,
}
