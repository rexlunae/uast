use crate::library::{RunRequest, RunResult};
use std::io;

/// The outside world a Python program sees through its library: files, the
/// environment, the clock and the machine. Tests give a virtual one.
pub trait Environment {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>>;
    fn write(&mut self, path: &str, contents: &[u8], append: bool) -> io::Result<()>;
    fn exists(&mut self, path: &str) -> bool;
    fn is_dir(&mut self, path: &str) -> bool;
    /// Whether `path` is a file that can be run. Where the environment
    /// knows no permissions, every file can.
    fn is_executable(&mut self, path: &str) -> bool {
        self.exists(path) && !self.is_dir(path)
    }
    /// The names in a directory, sorted.
    fn list_dir(&mut self, path: &str) -> io::Result<Vec<String>>;
    fn make_dir(&mut self, path: &str) -> io::Result<()>;
    fn remove(&mut self, path: &str) -> io::Result<()>;
    /// Removes an empty directory.
    fn remove_dir(&mut self, path: &str) -> io::Result<()> {
        self.remove(path)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()>;
    /// Seconds since the Unix epoch at which the file last changed.
    fn modified(&mut self, path: &str) -> io::Result<f64>;
    /// Every environment variable, sorted by name.
    fn variables(&mut self) -> Vec<(String, String)>;
    fn current_dir(&mut self) -> String;
    fn set_current_dir(&mut self, path: &str) -> io::Result<()>;
    /// Seconds since the Unix epoch.
    fn now(&mut self) -> f64;
    fn cpu_count(&mut self) -> usize;
    /// Runs a program to completion: `argv[0]` with the rest as arguments,
    /// in `cwd`, with `input` on its standard input and `variables` (when
    /// given) as its whole environment. Gives its exit status, standard
    /// output and standard error.
    fn run(&mut self, request: &RunRequest) -> io::Result<RunResult>;
    /// Writes to the program's standard output (`false`) or error (`true`).
    fn output(&mut self, error: bool, text: &str);
}
