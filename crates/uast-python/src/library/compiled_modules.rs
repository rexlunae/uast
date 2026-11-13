use std::collections::HashMap;
use uast_eval::Code;

/// Python modules compiled to Rust ahead of a run, which run in place of
/// the files they were compiled from.
///
/// A module is compiled from one file as one module: its name, its file
/// and its package are part of what it does (`__name__`, `__file__`, its
/// relative imports). So it stands in only where that file is loaded as
/// that module; anywhere else the file is read and evaluated.
#[derive(Clone, Default)]
pub struct CompiledModules {
    /// What makes each module's code, by its file and its name.
    modules: HashMap<(String, String), fn() -> Code>,
}

impl CompiledModules {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the module compiled from the file `path` as the module `name`
    /// (`"__main__"` for a script).
    pub fn with(mut self, path: &str, name: &str, code: fn() -> Code) -> Self {
        self.modules
            .insert((path.to_string(), name.to_string()), code);
        self
    }

    /// The code of the file `path` loaded as the module `name`, when it
    /// was compiled.
    pub(crate) fn code(&self, path: &str, name: &str) -> Option<Code> {
        self.modules
            .get(&(path.to_string(), name.to_string()))
            .map(|code| code())
    }
}
