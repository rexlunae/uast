use crate::Value;

/// How one finder of the program's is asked for a module, where the
/// host's language lets programs supply finders (Python's
/// `sys.meta_path`): the module that defines the asking function, the
/// function's name there, and the finder. Called with a module's name and
/// the finder, the function gives the module, or the language's null when
/// the finder has none of that name.
#[derive(Debug, Clone)]
pub struct ModuleFinder {
    pub module: String,
    pub function: String,
    pub finder: Value,
}
