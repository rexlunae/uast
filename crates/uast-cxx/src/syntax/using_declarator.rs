use super::Name;

/// One name a using-declaration brings in: `typename T::type`, `Base::f...`.
#[derive(Debug, Clone, PartialEq)]
pub struct UsingDeclarator {
    pub name: Name,
    /// Whether `typename` was written before it.
    pub typename: bool,
    /// Whether `...` follows it (a pack of bases' members).
    pub pack: bool,
}
