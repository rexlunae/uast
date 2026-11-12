use std::collections::BTreeSet;

/// The files a run touched, as absolute paths in the terms of the
/// environment that recorded them: what it read (the script and the modules
/// it imported among them), the directories it listed, the paths it only
/// looked at, and what it wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileAccesses {
    /// Files whose contents were read.
    pub read: BTreeSet<String>,
    /// Directories whose entries were listed.
    pub listed: BTreeSet<String>,
    /// Paths it asked about without reading them: whether they exist, are
    /// directories, links or programs, and their status, mode and times. A
    /// step that branches on one depends on it too, though it may not exist;
    /// what to do with them is the caller's to decide.
    pub probed: BTreeSet<String>,
    /// Files written, made, or renamed or linked into place.
    pub written: BTreeSet<String>,
}

impl FileAccesses {
    /// What the run depends on by its contents: every file it read and
    /// directory it listed, less the files it wrote itself (a file a run
    /// writes and then reads back is its own output, not an input). The
    /// paths it only [`probed`](Self::probed) are not among them.
    pub fn inputs(&self) -> BTreeSet<String> {
        self.read
            .iter()
            .chain(&self.listed)
            .filter(|path| !self.written.contains(*path))
            .cloned()
            .collect()
    }
}
