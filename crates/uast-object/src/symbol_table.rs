/// Which of an object file's symbol tables a symbol was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SymbolTable {
    Static,
    Dynamic,
}

impl SymbolTable {
    /// The text the `table` attribute carries.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            SymbolTable::Static => "static",
            SymbolTable::Dynamic => "dynamic",
        }
    }
}
