use std::collections::BTreeSet;

/// The files a run touched, as absolute paths in the terms of the
/// environment that recorded them: what it read (the script and the modules
/// it imported among them), the directories it listed, the paths it only
/// looked at, and what it wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileAccesses {
    /// Files whose contents were read from outside the run: read before
    /// the run had written them (a read of what it wrote itself is of its
    /// own output, and not kept). One read and later overwritten stays.
    pub read: BTreeSet<String>,
    /// Directories whose entries were listed, before the run had made or
    /// written them.
    pub listed: BTreeSet<String>,
    /// Paths it asked about without reading them (whether they exist, are
    /// directories, links or programs, and their status, mode and times),
    /// and paths it failed to read or list, before it had written them. A
    /// step that branches on one depends on it too, though it may not
    /// exist; what to do with them is the caller's to decide.
    pub probed: BTreeSet<String>,
    /// Files written, made, or renamed or linked into place.
    pub written: BTreeSet<String>,
}

impl FileAccesses {
    /// What the run depends on by its contents: every file it read and
    /// directory it listed from outside itself. Whether a path is its own
    /// output was decided when it was read, so a file read and then
    /// overwritten is still an input. The paths it only
    /// [`probed`](Self::probed) are not among them.
    pub fn inputs(&self) -> BTreeSet<String> {
        self.read.iter().chain(&self.listed).cloned().collect()
    }
}
