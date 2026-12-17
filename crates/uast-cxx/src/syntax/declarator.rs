use super::{Attribute, Definition, Name, Tokens, TypeName, VirtSpecifier};

/// One name a simple declaration declares, with its type and what follows.
#[derive(Debug, Clone, PartialEq)]
pub struct Declarator {
    /// None for an abstract declarator (an unnamed bit-field or parameter).
    pub name: Option<Name>,
    pub ty: TypeName,
    pub attributes: Vec<Attribute>,
    pub bit_width: Option<Tokens>,
    pub initializer: Option<Tokens>,
    pub definition: Definition,
    /// `override` or `final` after a member function's parameters.
    pub virt_specifiers: Vec<VirtSpecifier>,
    /// The symbol name from an `asm("...")` / `__asm("...")` label on the
    /// declarator, if written.
    pub asm_label: Option<String>,
    /// Trailing `requires` clause on the declarator, if written.
    pub trailing_requires: Option<Tokens>,
    pub at: usize,
}
