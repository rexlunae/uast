use crate::{FileSystem, Host};
use std::path::Path;
use uast_python::ScriptRun;

/// A [`Host`] that reads files from disk and runs the Python scripts that
/// `exec_script` names in-process, through `uast-python`, rather than
/// starting an interpreter. A script that exits nonzero, or that uses
/// Python the frontend cannot run, is an error naming it.
#[derive(Debug, Clone, Copy, Default)]
pub struct PythonScripts;

impl Host for PythonScripts {
    fn read(&mut self, path: &Path) -> Result<String, String> {
        FileSystem.read(path)
    }

    fn exists(&mut self, path: &Path) -> bool {
        FileSystem.exists(path)
    }

    fn is_dir(&mut self, path: &Path) -> bool {
        FileSystem.is_dir(path)
    }

    fn list_dir(&mut self, path: &Path) -> Result<Vec<(String, bool)>, String> {
        FileSystem.list_dir(path)
    }

    fn getenv(&mut self, name: &str) -> String {
        FileSystem.getenv(name)
    }

    fn exec_script(
        &mut self,
        script: &Path,
        args: &[String],
        dir: &Path,
    ) -> Result<String, String> {
        let shown = script.display();
        let run = ScriptRun::of(&script.to_string_lossy(), args, &dir.to_string_lossy())
            .map_err(|e| format!("exec_script({shown}): {e}"))?;
        if run.status == 0 {
            Ok(run.stdout)
        } else {
            Err(format!(
                "exec_script({shown}) exited with status {}: {}",
                run.status,
                run.stderr.trim_end()
            ))
        }
    }
}
