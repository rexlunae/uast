/// What running one `BUILD.gn` added to the evaluation, kept while it runs
/// for a platform other than the machine's: when the directory is then
/// left out ([`Loader::left_out`]), all of it is taken back, so nothing it
/// defined before it stopped, nor anything it asked for, stays.
///
/// [`Loader::left_out`]: crate::loader::Loader
#[derive(Debug, Default)]
pub(crate) struct Journal {
    /// Targets defined, by key.
    pub targets: Vec<String>,
    /// Configs defined, by key.
    pub configs: Vec<String>,
    /// Toolchains defined, by key.
    pub toolchains: Vec<String>,
    /// Targets newly marked as needed.
    pub wanted: Vec<String>,
    /// Targets whose dependencies were newly asked for.
    pub expanded: Vec<String>,
    /// How long the queue of directories to load was before.
    pub queue: usize,
}

impl Journal {
    /// What a nested run added, kept as this run's too.
    pub fn absorb(&mut self, inner: Journal) {
        self.targets.extend(inner.targets);
        self.configs.extend(inner.configs);
        self.toolchains.extend(inner.toolchains);
        self.wanted.extend(inner.wanted);
        self.expanded.extend(inner.expanded);
    }
}
