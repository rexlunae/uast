use crate::library::path_module::{join, normpath};
use crate::library::{
    Captured, Environment, FileStatus, InputWanted, PathMap, RunRequest, RunResult,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::rc::Rc;

/// An [`Environment`] in which a script sees virtual paths, which a
/// [`PathMap`] places on the machine. Its working directory is virtual too:
/// a relative path is taken from it, `..` collapsed as text (the virtual
/// tree has no links), and then mapped.
///
/// With a [`confined`](PathMap::confined) map, reading, writing or
/// listing a path outside every virtual directory fails as the system
/// fails a forbidden path (`PermissionError` naming it, which the script
/// may catch), and a question that cannot fail (whether it exists, is a
/// directory, a link or a program) is answered no. Either way the path is
/// kept among the [`escaped`](Self::escaped) ones, for the caller to
/// refuse the step naming them.
///
/// A program the script runs is given real paths where they can be told:
/// its working directory, the program itself, and any argument that is an
/// absolute path in a virtual directory, and any environment variable whose
/// value is one. A relative path among its
/// arguments, or a path inside a longer argument (`--out=gen/x`), is passed
/// as it is and taken from the real working directory. A program named by
/// an absolute path outside the virtual directories (`/usr/bin/env`) is run
/// as it is, confined or not.
#[derive(Debug)]
pub struct MappedEnvironment<E> {
    inner: E,
    map: PathMap,
    dir: String,
    variables: Vec<(String, String)>,
    escaped: Rc<RefCell<BTreeSet<String>>>,
}

impl<E: Environment> MappedEnvironment<E> {
    /// `inner` seen through `map`, with the virtual working directory
    /// `dir` (absolute).
    pub fn new(inner: E, map: PathMap, dir: &str) -> Self {
        Self {
            inner,
            map,
            dir: normpath(dir),
            variables: Vec::new(),
            escaped: Rc::default(),
        }
    }

    /// The environment with the variable `name` set to `value`, over what
    /// the machine has: `TMPDIR` naming a virtual directory gives the
    /// script's temporary files a place in the tree.
    pub fn with_variable(mut self, name: &str, value: &str) -> Self {
        self.variables.retain(|(n, _)| n != name);
        self.variables.push((name.to_string(), value.to_string()));
        self
    }

    /// The virtual paths outside every virtual directory that a confined
    /// run was refused or told were not there; shared, so it can be read
    /// after the environment has been handed to the run.
    pub fn escaped(&self) -> Rc<RefCell<BTreeSet<String>>> {
        self.escaped.clone()
    }

    /// The virtual path `path`, taken from the working directory.
    fn virtual_path(&self, path: &str) -> String {
        if path.starts_with('/') {
            normpath(path)
        } else {
            normpath(&join(&[self.dir.clone(), path.to_string()]))
        }
    }

    /// Where `path` is on the machine; refused, and kept among the escaped
    /// paths, when a confined map does not hold it.
    fn at(&self, path: &str) -> io::Result<String> {
        let path = self.virtual_path(path);
        self.map.resolve(&path).inspect_err(|_| {
            self.escaped.borrow_mut().insert(path);
        })
    }

    /// Where `path` is on the machine, for a question that cannot fail:
    /// `None`, kept among the escaped paths, when the map refuses it.
    fn probe(&self, path: &str) -> Option<String> {
        let path = self.virtual_path(path);
        let real = self.map.resolve(&path).ok();
        if real.is_none() {
            self.escaped.borrow_mut().insert(path);
        }
        real
    }
}

impl<E: Captured> Captured for MappedEnvironment<E> {
    fn printed(&self) -> Rc<RefCell<(String, String)>> {
        self.inner.printed()
    }
}

impl<E: Environment> Environment for MappedEnvironment<E> {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        let path = self.at(path)?;
        self.inner.read(&path)
    }
    fn write(&mut self, path: &str, contents: &[u8], append: bool) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.write(&path, contents, append)
    }
    fn exists(&mut self, path: &str) -> bool {
        self.probe(path)
            .is_some_and(|path| self.inner.exists(&path))
    }
    fn create_new(&mut self, path: &str) -> io::Result<Option<(u64, u64)>> {
        let path = self.at(path)?;
        self.inner.create_new(&path)
    }
    fn write_own(
        &mut self,
        path: &str,
        contents: &[u8],
        append: bool,
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.write_own(&path, contents, append, made)
    }
    fn is_dir(&mut self, path: &str) -> bool {
        self.probe(path)
            .is_some_and(|path| self.inner.is_dir(&path))
    }
    fn is_executable(&mut self, path: &str) -> bool {
        self.probe(path)
            .is_some_and(|path| self.inner.is_executable(&path))
    }
    fn mode(&mut self, path: &str) -> io::Result<u32> {
        let path = self.at(path)?;
        self.inner.mode(&path)
    }
    fn is_link(&mut self, path: &str) -> bool {
        self.probe(path)
            .is_some_and(|path| self.inner.is_link(&path))
    }
    fn read_link(&mut self, path: &str) -> io::Result<String> {
        let path = self.at(path)?;
        let target = self.inner.read_link(&path)?;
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
            self.map.resolve(target)?
        } else {
            target.to_string()
        };
        let path = self.at(path)?;
        self.inner.symlink(&target, &path)
    }
    fn copy_mode(&mut self, from: &str, to: &str) -> io::Result<()> {
        let (from, to) = (self.at(from)?, self.at(to)?);
        self.inner.copy_mode(&from, &to)
    }
    fn set_mode(&mut self, path: &str, mode: u32) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.set_mode(&path, mode)
    }
    fn copy_times(&mut self, from: &str, to: &str) -> io::Result<()> {
        let (from, to) = (self.at(from)?, self.at(to)?);
        self.inner.copy_times(&from, &to)
    }
    fn create_file(&mut self, path: &str, mode: u32, exclusive: bool) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.create_file(&path, mode, exclusive)
    }
    fn set_times(&mut self, path: &str, accessed: f64, modified: f64) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.set_times(&path, accessed, modified)
    }
    fn set_times_ns(&mut self, path: &str, accessed: i128, modified: i128) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.set_times_ns(&path, accessed, modified)
    }
    fn list_dir(&mut self, path: &str) -> io::Result<Vec<String>> {
        let path = self.at(path)?;
        self.inner.list_dir(&path)
    }
    fn make_dir(&mut self, path: &str) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.make_dir(&path)
    }
    fn remove(&mut self, path: &str) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.remove(&path)
    }
    fn remove_dir(&mut self, path: &str) -> io::Result<()> {
        let path = self.at(path)?;
        self.inner.remove_dir(&path)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        let (from, to) = (self.at(from)?, self.at(to)?);
        self.inner.rename(&from, &to)
    }
    fn modified(&mut self, path: &str) -> io::Result<f64> {
        let path = self.at(path)?;
        self.inner.modified(&path)
    }
    fn status(&mut self, path: &str) -> io::Result<FileStatus> {
        let path = self.at(path)?;
        self.inner.status(&path)
    }
    fn variables(&mut self) -> Vec<(String, String)> {
        let mut variables = self.inner.variables();
        variables.retain(|(name, _)| !self.variables.iter().any(|(n, _)| n == name));
        variables.extend(self.variables.iter().cloned());
        variables.sort();
        variables
    }
    fn current_dir(&mut self) -> String {
        self.dir.clone()
    }
    fn set_current_dir(&mut self, path: &str) -> io::Result<()> {
        let dir = self.virtual_path(path);
        if !self.inner.is_dir(&self.map.resolve(&dir)?) {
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
                // The program, found from the directory it runs in; one
                // the machine has outside the tree is run as it is.
                let program = normpath(&join(&[cwd.clone(), argument.clone()]));
                *argument = match self.map.lookup(&program) {
                    Some(real) => real,
                    None if argument.starts_with('/') => program,
                    None => self.map.resolve(&program)?,
                };
            } else if argument.starts_with('/')
                && let Some(real) = self.map.lookup(argument)
            {
                *argument = real;
            }
        }
        request.cwd = Some(self.map.resolve(&cwd)?);
        if request.variables.is_some() || !self.variables.is_empty() {
            let mut variables = request.variables.take().unwrap_or_else(|| self.variables());
            // A variable naming a virtual directory (`TMPDIR`) names the
            // real one for a program that is not in the tree.
            for (_, value) in &mut variables {
                if value.starts_with('/')
                    && let Some(real) = self.map.lookup(value)
                {
                    *value = real;
                }
            }
            request.variables = Some(variables);
        }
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
