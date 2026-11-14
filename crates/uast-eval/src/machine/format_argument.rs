//! An argument of a C variadic call, for `printf` formatting.

/// One argument a C variadic call passed, as the machine holds it.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Argument {
    Int(i128),
    Float(f64),
}
