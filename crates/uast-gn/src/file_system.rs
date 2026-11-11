use crate::Host;
use std::path::Path;

/// A [`Host`] that reads files from disk and runs no scripts: an
/// `exec_script` is an error naming the script.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileSystem;

impl Host for FileSystem {
    fn read(&mut self, path: &Path) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
    }

    fn exists(&mut self, path: &Path) -> bool {
        path.is_file()
    }

    fn is_dir(&mut self, path: &Path) -> bool {
        path.is_dir()
    }

    fn list_dir(&mut self, path: &Path) -> Result<Vec<(String, bool)>, String> {
        let entries =
            std::fs::read_dir(path).map_err(|e| format!("cannot list {}: {e}", path.display()))?;
        let mut out = vec![];
        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot list {}: {e}", path.display()))?;
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            out.push((entry.file_name().to_string_lossy().into_owned(), is_dir));
        }
        Ok(out)
    }

    fn getenv(&mut self, name: &str) -> String {
        std::env::var(name).unwrap_or_default()
    }

    fn exec_script(
        &mut self,
        script: &Path,
        _args: &[String],
        _dir: &Path,
    ) -> Result<String, String> {
        Err(format!(
            "exec_script({}) needs the script's result, and scripts are not run",
            script.display()
        ))
    }
}
