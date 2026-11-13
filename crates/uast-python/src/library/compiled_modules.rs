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
///
/// The file is named as it is loaded, which is by a relative path when a
/// relative `sys.path` entry leads to it. Such a path names another file
/// from another directory, so more than one module may be compiled for
/// one path and name: the one compiled from what the file holds is run.
#[derive(Clone, Default)]
pub struct CompiledModules {
    /// The modules, by the path their file is loaded by and their name.
    modules: HashMap<(String, String), Vec<CompiledModule>>,
}

impl CompiledModules {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the module compiled from the file loaded by `path`, which held
    /// `source` then, as the module `name` (`"__main__"` for a script).
    pub fn with(
        mut self,
        path: &str,
        name: &str,
        source: SourceDigest,
        code: fn() -> Code,
    ) -> Self {
        self.modules
            .entry((path.to_string(), name.to_string()))
            .or_default()
            .push(CompiledModule { source, code });
        self
    }

    /// The code of the file loaded by `path`, which holds `source`, as the
    /// module `name`: when it was compiled, from what the file holds now.
    pub(crate) fn code(&self, path: &str, name: &str, source: &[u8]) -> Option<Code> {
        let compiled = self.modules.get(&(path.to_string(), name.to_string()))?;
        let source = SourceDigest::of(source);
        compiled
            .iter()
            .find(|module| module.source == source)
            .map(|module| (module.code)())
    }
}
