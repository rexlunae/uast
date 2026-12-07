/// What a conditional directive tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ConditionKind {
    /// An expression (`#if`, `#elif`).
    If,
    /// A name that is defined (`#ifdef`, `#elifdef`).
    Ifdef,
    /// A name that is not defined (`#ifndef`, `#elifndef`).
    Ifndef,
}
