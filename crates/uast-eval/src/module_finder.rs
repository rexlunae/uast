/// A function of the program's that finds modules the host does not, as
/// the host's language lets programs supply (Python's `sys.meta_path`):
/// the module that defines the function, and its name there. Called with
/// a module's name, it gives the module, or the language's null when it
/// has none of that name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleFinder {
    pub module: String,
    pub function: String,
}
