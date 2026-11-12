use std::io;
use std::path::{Path, PathBuf};
mod run;
pub use run::Run;
mod ran;
pub use ran::Ran;
mod metadata;
pub use metadata::Metadata;
mod real_system;
pub use real_system::RealSystem;
mod child;
pub use child::Child;
mod deferred;
pub use deferred::Deferred;
mod real_child;
pub use real_child::RealChild;

/// The machine a Rust program run in-process reads and changes: its files
/// and the programs it starts. Every path is absolute. The program's own
/// environment and working directory are the [`RustHost`]'s
/// (crate::RustHost), not the machine's.
pub trait System {
    fn read(&mut self, path: &Path) -> io::Result<Vec<u8>>;
    fn write(&mut self, path: &Path, contents: &[u8], append: bool) -> io::Result<()>;
    fn create_dir(&mut self, path: &Path, all: bool) -> io::Result<()>;
    fn remove_file(&mut self, path: &Path) -> io::Result<()>;
    fn remove_dir(&mut self, path: &Path, all: bool) -> io::Result<()>;
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()>;
    fn copy(&mut self, from: &Path, to: &Path) -> io::Result<u64>;
    fn metadata(&mut self, path: &Path, follow: bool) -> io::Result<Metadata>;
    fn read_dir(&mut self, path: &Path) -> io::Result<Vec<String>>;
    fn canonicalize(&mut self, path: &Path) -> io::Result<PathBuf>;
    fn read_link(&mut self, path: &Path) -> io::Result<PathBuf>;
    /// Runs a program to its end.
    fn run(&mut self, run: &Run) -> io::Result<Ran>;
    /// Starts a program, which runs alongside until it is waited for. A
    /// system that runs programs only to their end runs it when it is
    /// waited for, with the input written to it by then.
    fn spawn(&mut self, run: &Run) -> io::Result<Box<dyn Child>> {
        Ok(Box::new(Deferred::new(run.clone())))
    }
}
