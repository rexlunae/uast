use crate::library::compiled_module::CompiledModule;
use crate::library::source_digest::SourceDigest;
use std::collections::HashMap;
use uast_eval::Code;

/// Python modules compiled to Rust ahead of a run, which run in place of
/// the files they were compiled from.
///
/// A module is compiled from one file as one module: its name, its file
/// and its package are part of what it does (`__name__`, `__file__`, its
/// relative imports). So it stands in only where that file is loaded as
/// that module, and only while the file holds what it was compiled from;
/// anywhere else, and once the file has changed, the file is read and
/// evaluated.
#[derive(Clone, Default)]
pub struct CompiledModules {
    /// Each module, by its file and its name.
    modules: HashMap<(String, String), CompiledModule>,
}

impl CompiledModules {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the module compiled from the file `path`, which held `source`
    /// then, as the module `name` (`"__main__"` for a script).
    pub fn with(
        mut self,
        path: &str,
        name: &str,
        source: SourceDigest,
        code: fn() -> Code,
    ) -> Self {
        self.modules.insert(
            (path.to_string(), name.to_string()),
            CompiledModule { source, code },
        );
        self
    }

    /// The code of the file `path`, which holds `source`, loaded as the
    /// module `name`: when it was compiled, from what the file holds now.
    pub(crate) fn code(&self, path: &str, name: &str, source: &[u8]) -> Option<Code> {
        let module = self.modules.get(&(path.to_string(), name.to_string()))?;
        (module.source == SourceDigest::of(source)).then(module.code)
    }
}
