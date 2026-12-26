use crate::{ExportFiles, MozInfo};
use anyhow::Result;
use std::path::Path;

/// The export, read for one run.
#[derive(Debug, Clone)]
pub struct Record {
    /// The options, as the build recorded them.
    pub info: MozInfo,
    /// Its files.
    pub files: ExportFiles,
}

impl Record {
    /// Reads the export `export` of the build directory `build_dir` of
    /// `root`: its options, and its files.
    pub fn open(root: &Path, export: ExportFiles) -> Result<Self> {
        let info = MozInfo::read(root, &export.mozinfo)?;
        Ok(Record {
            info,
            files: export,
        })
    }

    /// The build directory the export is in, relative to the source root:
    /// the one that was selected, which the export's paths are relative to.
    pub fn build_dir(&self) -> String {
        self.files.build_dir.clone()
    }
}
