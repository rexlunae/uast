use crate::library::path_module::{join, normpath};
use crate::library::{
    Captured, Environment, FileStatus, InputWanted, PathMap, RunRequest, RunResult,
};
use std::cell::RefCell;
use std::io;
use std::rc::Rc;

/// An [`Environment`] in which a script sees virtual paths, which a
/// [`PathMap`] places on the machine. Its working directory is virtual too:
/// a relative path is taken from it, `..` collapsed as text (the virtual
/// tree has no links), and then mapped.
///
/// A program the script runs is given real paths where they can be told:
/// its working directory, the program itself, and any argument that is an
/// absolute path in a virtual directory. A relative path among its
/// arguments, or a path inside a longer argument (`--out=gen/x`), is passed
/// as it is and taken from the real working directory.
#[derive(Debug)]
pub struct MappedEnvironment<E> {
    inner: E,
    map: PathMap,
    dir: String,
}

impl<E: Environment> MappedEnvironment<E> {
    /// `inner` seen through `map`, with the virtual working directory
    /// `dir` (absolute).
    pub fn new(inner: E, map: PathMap, dir: &str) -> Self {
        Self {
            inner,
            map,
            dir: normpath(dir),
        }
    }

    /// The virtual path `path`, taken from the working directory.
    fn virtual_path(&self, path: &str) -> String {
        if path.starts_with('/') {
            normpath(path)
        } else {
            normpath(&join(&[self.dir.clone(), path.to_string()]))
        }
    }

    /// Where `path` is on the machine.
    fn at(&self, path: &str) -> String {
        self.map.real(&self.virtual_path(path))
    }
}

impl<E: Captured> Captured for MappedEnvironment<E> {
    fn printed(&self) -> Rc<RefCell<(String, String)>> {
        self.inner.printed()
    }
}

impl<E: Environment> Environment for MappedEnvironment<E> {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        self.inner.read(&self.at(path))
    }
    fn write(&mut self, path: &str, contents: &[u8], append: bool) -> io::Result<()> {
        self.inner.write(&self.at(path), contents, append)
    }
    fn exists(&mut self, path: &str) -> bool {
        self.inner.exists(&self.at(path))
    }
    fn create_new(&mut self, path: &str) -> io::Result<Option<(u64, u64)>> {
        self.inner.create_new(&self.at(path))
    }
    fn write_own(
        &mut self,
        path: &str,
        contents: &[u8],
        append: bool,
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        self.inner.write_own(&self.at(path), contents, append, made)
    }
    fn is_dir(&mut self, path: &str) -> bool {
        self.inner.is_dir(&self.at(path))
    }
    fn is_executable(&mut self, path: &str) -> bool {
        self.inner.is_executable(&self.at(path))
    }
    fn mode(&mut self, path: &str) -> io::Result<u32> {
        self.inner.mode(&self.at(path))
    }
    fn is_link(&mut self, path: &str) -> bool {
        self.inner.is_link(&self.at(path))
    }
    fn read_link(&mut self, path: &str) -> io::Result<String> {
        let target = self.inner.read_link(&self.at(path))?;
        // An absolute target is the machine's; the script sees it as a
        // virtual path when the map holds it.
        Ok(if target.starts_with('/') {
            self.map.virtual_of(&target).unwrap_or(target)
        } else {
            target
        })
    }
    fn symlink(&mut self, target: &str, path: &str) -> io::Result<()> {
        // A relative target is taken from the link's own directory, by the
        // system, and is left as it is.
        let target = if target.starts_with('/') {
            self.map.real(target)
        } else {
            target.to_string()
        };
        self.inner.symlink(&target, &self.at(path))
    }
    fn copy_mode(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.inner.copy_mode(&self.at(from), &self.at(to))
    }
    fn set_mode(&mut self, path: &str, mode: u32) -> io::Result<()> {
        self.inner.set_mode(&self.at(path), mode)
    }
    fn copy_times(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.inner.copy_times(&self.at(from), &self.at(to))
    }
    fn create_file(&mut self, path: &str, mode: u32, exclusive: bool) -> io::Result<()> {
        self.inner.create_file(&self.at(path), mode, exclusive)
    }
    fn set_times(&mut self, path: &str, accessed: f64, modified: f64) -> io::Result<()> {
        self.inner.set_times(&self.at(path), accessed, modified)
    }
    fn set_times_ns(&mut self, path: &str, accessed: i128, modified: i128) -> io::Result<()> {
        self.inner.set_times_ns(&self.at(path), accessed, modified)
    }
    fn list_dir(&mut self, path: &str) -> io::Result<Vec<String>> {
        self.inner.list_dir(&self.at(path))
    }
    fn make_dir(&mut self, path: &str) -> io::Result<()> {
        self.inner.make_dir(&self.at(path))
    }
    fn remove(&mut self, path: &str) -> io::Result<()> {
        self.inner.remove(&self.at(path))
    }
    fn remove_dir(&mut self, path: &str) -> io::Result<()> {
        self.inner.remove_dir(&self.at(path))
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.inner.rename(&self.at(from), &self.at(to))
    }
    fn modified(&mut self, path: &str) -> io::Result<f64> {
        self.inner.modified(&self.at(path))
    }
    fn status(&mut self, path: &str) -> io::Result<FileStatus> {
        self.inner.status(&self.at(path))
    }
    fn variables(&mut self) -> Vec<(String, String)> {
        self.inner.variables()
    }
    fn current_dir(&mut self) -> String {
        self.dir.clone()
    }
    fn set_current_dir(&mut self, path: &str) -> io::Result<()> {
        let dir = self.virtual_path(path);
        if !self.inner.is_dir(&self.map.real(&dir)) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no such directory: {dir}"),
            ));
        }
        self.dir = dir;
        Ok(())
    }
    fn now(&mut self) -> f64 {
        self.inner.now()
    }
    fn cpu_count(&mut self) -> usize {
        self.inner.cpu_count()
    }
    fn run(&mut self, request: &RunRequest) -> io::Result<RunResult> {
        let mut request = request.clone();
        let cwd = self.virtual_path(request.cwd.as_deref().unwrap_or("."));
        for (index, argument) in request.argv.iter_mut().enumerate() {
            if index == 0 && argument.contains('/') {
                // The program, found from the directory it runs in.
                *argument = self
                    .map
                    .real(&normpath(&join(&[cwd.clone(), argument.clone()])));
            } else if argument.starts_with('/')
                && let Some(real) = self.map.lookup(argument)
            {
                *argument = real;
            }
        }
        request.cwd = Some(self.map.real(&cwd));
        self.inner.run(&request)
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
