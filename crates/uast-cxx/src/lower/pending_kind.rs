/// What a pending function's body is lowered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PendingKind {
    /// A function's written body.
    Function,
    /// The default constructor a class has without one of its own
    /// written: its bases and members initialized as their declarations
    /// say.
    DefaultConstructor,
    /// The destructor a class has without one written, when its bases or
    /// members must be destroyed: they are, in reverse order.
    DefaultDestructor,
}
