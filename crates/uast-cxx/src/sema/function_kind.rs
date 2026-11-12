/// What kind of function a declaration declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FunctionKind {
    Free,
    Method,
    Constructor,
    Destructor,
    Conversion,
}
