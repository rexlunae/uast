use std::path::Path;

/// What evaluating GN needs from outside the files themselves: reading
/// files, the environment, and running the scripts that `exec_script` names.
pub trait Host {
    /// The contents of the file at `path`.
    fn read(&mut self, path: &Path) -> Result<String, String>;
    /// Whether a file is at `path`.
    fn exists(&mut self, path: &Path) -> bool;
    /// Whether a directory is at `path`.
    fn is_dir(&mut self, path: &Path) -> bool;
    /// The entries of directory `path`: each name, and whether it is a
    /// directory.
    fn list_dir(&mut self, path: &Path) -> Result<Vec<(String, bool)>, String>;
    /// The value of environment variable `name`, empty when it is unset.
    fn getenv(&mut self, name: &str) -> String;
    /// What `script` prints when run with `args` in directory `dir`, for
    /// `exec_script`.
    fn exec_script(&mut self, script: &Path, args: &[String], dir: &Path)
    -> Result<String, String>;
}
