use std::collections::BTreeSet;

/// The files a run touched, as absolute paths in the terms of the
/// environment that recorded them: what it read (the script and the modules
/// it imported among them), the directories it listed, and what it wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileAccesses {
    /// Files whose contents were read.
    pub read: BTreeSet<String>,
    /// Directories whose entries were listed.
    pub listed: BTreeSet<String>,
    /// Files written, made, or renamed or linked into place.
    pub written: BTreeSet<String>,
}

impl FileAccesses {
    /// What the run depends on: every file it read and directory it
    /// listed, less the files it wrote itself (a file a run writes and then
    /// reads back is its own output, not an input).
    pub fn inputs(&self) -> BTreeSet<String> {
        self.read
            .iter()
            .chain(&self.listed)
            .filter(|path| !self.written.contains(*path))
            .cloned()
            .collect()
    }
}
