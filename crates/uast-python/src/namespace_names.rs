/// The names a body (a module's, a function's or a class's) binds, for
/// `locals()`.
#[derive(Default)]
pub(crate) struct NamespaceNames {
    pub names: Vec<String>,
    /// In a class body, the variable holding what `locals()` gave, whose
    /// changes become the class's members.
    pub class_locals: Option<String>,
    /// Whether the body calls `locals()`.
    pub used: bool,
    /// In a class body, the names it declares `global`, as written and as
    /// the module holds them (private ones mangled with the class's name),
    /// which `del` takes from the module rather than the class.
    pub globals: Vec<(String, String)>,
    /// In a class body, the names it declares `nonlocal`, which `del` takes
    /// from the function around it.
    pub nonlocals: Vec<(String, String)>,
}
