use crate::library::path_module::{join, normpath};
use crate::library::{
    Captured, Environment, FileAccesses, FileStatus, InputWanted, RunRequest, RunResult,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::rc::Rc;

/// An [`Environment`] that does what the one it wraps does and records the
/// files a script read, listed, probed and wrote, as absolute paths
/// (relative ones taken from the script's working directory, `..` collapsed
/// as text). Whether a path it touches is its own output is decided when it
/// touches it: by whether it had written (or made) that path by then.
///
/// What a build step read is what it depends on, whether or not the build
/// declared it: the files it was given, the modules it imported, and any
/// file it opened on its own.
#[derive(Debug)]
pub struct TracedEnvironment<E> {
    inner: E,
    accesses: Rc<RefCell<FileAccesses>>,
}

impl<E: Environment> TracedEnvironment<E> {
    /// `inner`, recorded.
    pub fn new(inner: E) -> Self {
        Self {
            inner,
            accesses: Rc::default(),
        }
    }

    /// What the run has touched so far; shared, so it can be read after
    /// the environment has been handed to the run.
    pub fn accesses(&self) -> Rc<RefCell<FileAccesses>> {
        self.accesses.clone()
    }

    fn at(&mut self, path: &str) -> String {
        if path.starts_with('/') {
            normpath(path)
        } else {
            normpath(&join(&[self.inner.current_dir(), path.to_string()]))
        }
    }

    /// Records `path` in the set `pick` chooses, unless the run has
    /// written it already: what it touches of its own output is not a
    /// dependency.
    fn record(&mut self, path: &str, pick: fn(&mut FileAccesses) -> &mut BTreeSet<String>) {
        let path = self.at(path);
        let mut accesses = self.accesses.borrow_mut();
        if !accesses.written.contains(&path) {
            pick(&mut accesses).insert(path);
        }
    }

    fn read_from(&mut self, path: &str) {
        self.record(path, |a| &mut a.read);
    }

    fn probed(&mut self, path: &str) {
        self.record(path, |a| &mut a.probed);
    }

    fn wrote(&mut self, path: &str) {
        let path = self.at(path);
        self.accesses.borrow_mut().written.insert(path);
    }
}

impl<E: Captured> Captured for TracedEnvironment<E> {
    fn printed(&self) -> Rc<RefCell<(String, String)>> {
        self.inner.printed()
    }
}

impl<E: Environment> Environment for TracedEnvironment<E> {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        match self.inner.read(path) {
            Ok(contents) => {
                self.read_from(path);
                Ok(contents)
            }
            // A run that falls back when a file is not there depends on
            // its not being there.
            Err(error) => {
                self.probed(path);
                Err(error)
            }
        }
    }
    fn write(&mut self, path: &str, contents: &[u8], append: bool) -> io::Result<()> {
        self.inner.write(path, contents, append)?;
        self.wrote(path);
        Ok(())
    }
    fn exists(&mut self, path: &str) -> bool {
        self.probed(path);
        self.inner.exists(path)
    }
    fn create_new(&mut self, path: &str) -> io::Result<Option<(u64, u64)>> {
        let made = self.inner.create_new(path)?;
        self.wrote(path);
        Ok(made)
    }
    fn write_own(
        &mut self,
        path: &str,
        contents: &[u8],
        append: bool,
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        self.inner.write_own(path, contents, append, made)?;
        self.wrote(path);
        Ok(())
    }
    fn write_at(&mut self, path: &str, at: u64, contents: &[u8]) -> io::Result<()> {
        self.inner.write_at(path, at, contents)?;
        self.wrote(path);
        Ok(())
    }
    fn write_own_at(
        &mut self,
        path: &str,
        at: u64,
        contents: &[u8],
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        self.inner.write_own_at(path, at, contents, made)?;
        self.wrote(path);
        Ok(())
    }
    fn is_dir(&mut self, path: &str) -> bool {
        self.probed(path);
        self.inner.is_dir(path)
    }
    fn is_executable(&mut self, path: &str) -> bool {
        self.probed(path);
        self.inner.is_executable(path)
    }
    fn mode(&mut self, path: &str) -> io::Result<u32> {
        self.probed(path);
        self.inner.mode(path)
    }
    fn access(&mut self, path: &str, mode: u32, follow: bool, effective: bool) -> bool {
        self.probed(path);
        self.inner.access(path, mode, follow, effective)
    }
    fn is_link(&mut self, path: &str) -> bool {
        self.probed(path);
        self.inner.is_link(path)
    }
    fn read_link(&mut self, path: &str) -> io::Result<String> {
        self.probed(path);
        self.inner.read_link(path)
    }
    fn symlink(&mut self, target: &str, path: &str) -> io::Result<()> {
        self.inner.symlink(target, path)?;
        self.wrote(path);
        Ok(())
    }
    fn copy_mode(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.inner.copy_mode(from, to)
    }
    fn set_mode(&mut self, path: &str, mode: u32) -> io::Result<()> {
        self.inner.set_mode(path, mode)
    }
    fn copy_times(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.inner.copy_times(from, to)
    }
    fn create_file(&mut self, path: &str, mode: u32, exclusive: bool) -> io::Result<()> {
        self.inner.create_file(path, mode, exclusive)?;
        self.wrote(path);
        Ok(())
    }
    fn set_times(&mut self, path: &str, accessed: f64, modified: f64) -> io::Result<()> {
        self.inner.set_times(path, accessed, modified)
    }
    fn set_times_ns(&mut self, path: &str, accessed: i128, modified: i128) -> io::Result<()> {
        self.inner.set_times_ns(path, accessed, modified)
    }
    fn list_dir(&mut self, path: &str) -> io::Result<Vec<String>> {
        match self.inner.list_dir(path) {
            Ok(names) => {
                self.record(path, |a| &mut a.listed);
                Ok(names)
            }
            Err(error) => {
                self.probed(path);
                Err(error)
            }
        }
    }
    fn make_dir(&mut self, path: &str) -> io::Result<()> {
        self.inner.make_dir(path)?;
        self.wrote(path);
        Ok(())
    }
    fn remove(&mut self, path: &str) -> io::Result<()> {
        self.inner.remove(path)
    }
    fn remove_dir(&mut self, path: &str) -> io::Result<()> {
        self.inner.remove_dir(path)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.inner.rename(from, to)?;
        self.wrote(to);
        Ok(())
    }
    fn modified(&mut self, path: &str) -> io::Result<f64> {
        self.probed(path);
        self.inner.modified(path)
    }
    fn status(&mut self, path: &str) -> io::Result<FileStatus> {
        self.probed(path);
        self.inner.status(path)
    }
    fn variables(&mut self) -> Vec<(String, String)> {
        self.inner.variables()
    }
    fn current_dir(&mut self) -> String {
        self.inner.current_dir()
    }
    fn set_current_dir(&mut self, path: &str) -> io::Result<()> {
        self.inner.set_current_dir(path)
    }
    fn now(&mut self) -> f64 {
        self.inner.now()
    }
    fn cpu_count(&mut self) -> usize {
        self.inner.cpu_count()
    }
    fn run(&mut self, request: &RunRequest) -> io::Result<RunResult> {
        self.inner.run(request)
    }
    fn output(&mut self, error: bool, text: &str) {
        self.inner.output(error, text);
    }
    fn output_bytes(&mut self, error: bool, bytes: &[u8]) {
        self.inner.output_bytes(error, bytes);
    }
    fn input(&mut self, wanted: InputWanted) -> Vec<u8> {
        self.inner.input(wanted)
    }
}
