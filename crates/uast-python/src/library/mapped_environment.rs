use crate::library::path_module::{join, normpath};
use crate::library::{
    Captured, Environment, FileStatus, InputWanted, PathMap, RunRequest, RunResult,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// An [`Environment`] in which a script sees virtual paths, which a
/// [`PathMap`] places on the machine. Its working directory is virtual too:
/// a relative path is taken from it, `..` collapsed as text (the virtual
/// tree has no links), and then mapped.
///
/// Every directory above a virtual directory is a directory, whatever is
/// at it on the machine, and its listing has the names that lead down to
/// the virtual directories beneath it: with `/src` and `/src/out/Release`
/// placed apart, `/src` lists `out` and `/src/out` lists `Release`.
///
/// With a [`confined`](PathMap::confined) map, a path outside every virtual
/// directory is refused, and so is a path that a symbolic link takes
/// outside every real directory of the map: where a file is decides, not
/// how it is named. Reading, writing or listing one fails as the system
/// fails a forbidden path (`PermissionError` naming it, which the script
/// may catch), and a question that cannot fail (whether it exists, is a
/// directory, a link or a program) is answered no. A confined script runs
/// no programs either: a tool a confined step needs is run in-process, once
/// it is translated, not as a program with the whole machine before it.
/// Every refused path or program is kept among the
/// [`escaped`](Self::escaped) ones, for the caller to refuse the step
/// naming them.
///
/// Unconfined, a program the script runs is given real paths where they
/// can be told: its working directory, the program itself, any argument
/// that is an absolute path in a virtual directory, and any environment
/// variable whose value is one. A relative path among its arguments, or a
/// path inside a longer argument (`--out=gen/x`), is passed as it is and
/// taken from the real working directory. A program named by an absolute
/// path outside the virtual directories (`/usr/bin/env`) is run as it is.
#[derive(Debug)]
pub struct MappedEnvironment<E> {
    inner: E,
    map: PathMap,
    /// The map's real directories with their links followed, for telling
    /// where a confined path really is.
    real_dirs: Vec<PathBuf>,
    dir: String,
    variables: Vec<(String, String)>,
    escaped: Rc<RefCell<BTreeSet<String>>>,
}

impl<E: Environment> MappedEnvironment<E> {
    /// `inner` seen through `map`, with the virtual working directory
    /// `dir` (absolute).
    pub fn new(inner: E, map: PathMap, dir: &str) -> Self {
        let real_dirs = map
            .real_dirs()
            .map(|dir| real_location(Path::new(dir)).unwrap_or_else(|_| PathBuf::from(dir)))
            .collect();
        Self {
            inner,
            map,
            real_dirs,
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

    /// The virtual paths and programs that a confined run was refused or
    /// told were not there; shared, so it can be read after the environment
    /// has been handed to the run.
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

    /// Where the virtual path `path` is on the machine: refused, when the
    /// map is confined, if it is outside the map or a link takes it there.
    fn place(&self, path: &str) -> io::Result<String> {
        let real = self.map.resolve(path)?;
        if !self.map.is_confined() {
            return Ok(real);
        }
        let inside = real_location(Path::new(&real))
            .is_ok_and(|real| self.real_dirs.iter().any(|dir| real.starts_with(dir)));
        if inside {
            Ok(real)
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{path} leads outside every directory the step was given"),
            ))
        }
    }

    /// Where `path` is on the machine; refused, and kept among the escaped
    /// paths, when a confined map does not hold it.
    fn at(&self, path: &str) -> io::Result<String> {
        let path = self.virtual_path(path);
        self.place(&path).inspect_err(|_| {
            self.escaped.borrow_mut().insert(path);
        })
    }

    /// Where `path` is on the machine, for a question that cannot fail:
    /// `None`, kept among the escaped paths, when the map refuses it.
    fn probe(&self, path: &str) -> Option<String> {
        self.at(path).ok()
    }

    /// Where `path` is on the machine, when it is above a virtual
    /// directory: `None` when the map does not hold it, which is not an
    /// escape, as the directory stands in the virtual tree.
    fn above_place(&self, path: &str) -> Option<String> {
        self.place(&self.virtual_path(path)).ok()
    }

    /// Whether `path` is a directory above a virtual one.
    fn above(&self, path: &str) -> bool {
        self.map.holds_beneath(&self.virtual_path(path))
    }
}

/// Where `path` really is: the deepest part of it that is there (a link
/// counts, followed or not) with its links followed, and the rest as it
/// is. A link that leads nowhere is an error.
fn real_location(path: &Path) -> io::Result<PathBuf> {
    let mut there = path;
    let mut rest = Vec::new();
    while std::fs::symlink_metadata(there).is_err() {
        let (Some(parent), Some(name)) = (there.parent(), there.file_name()) else {
            break;
        };
        rest.push(name);
        there = parent;
    }
    let mut real = std::fs::canonicalize(there)?;
    real.extend(rest.into_iter().rev());
    Ok(real)
}

/// What `stat` tells of a directory that stands only in the virtual tree.
fn virtual_dir_status() -> FileStatus {
    FileStatus {
        size: 0,
        accessed: 0.0,
        modified: 0.0,
        changed: 0.0,
        identity: None,
        nanoseconds: None,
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
        self.above(path)
            || self
                .probe(path)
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
        self.above(path)
            || self
                .probe(path)
                .is_some_and(|path| self.inner.is_dir(&path))
    }
    fn is_executable(&mut self, path: &str) -> bool {
        self.probe(path)
            .is_some_and(|path| self.inner.is_executable(&path))
    }
    fn mode(&mut self, path: &str) -> io::Result<u32> {
        if self.above(path) {
            return match self
                .above_place(path)
                .filter(|real| self.inner.is_dir(real))
            {
                Some(real) => self.inner.mode(&real),
                None => Ok(0o040755),
            };
        }
        let path = self.at(path)?;
        self.inner.mode(&path)
    }
    fn is_link(&mut self, path: &str) -> bool {
        !self.above(path)
            && self
                .probe(path)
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
            self.at(target)?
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
        if !self.above(path) {
            let path = self.at(path)?;
            return self.inner.list_dir(&path);
        }
        // What is there on the machine, where the map lets it be seen,
        // with the names that lead down to the virtual directories.
        let mut names = match self.above_place(path) {
            Some(real) if self.inner.is_dir(&real) => self.inner.list_dir(&real)?,
            _ => Vec::new(),
        };
        names.extend(self.map.names_beneath(&self.virtual_path(path)));
        names.sort();
        names.dedup();
        Ok(names)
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
        if self.above(path) {
            return Ok(self.status(path)?.modified);
        }
        let path = self.at(path)?;
        self.inner.modified(&path)
    }
    fn status(&mut self, path: &str) -> io::Result<FileStatus> {
        if self.above(path) {
            return Ok(
                match self
                    .above_place(path)
                    .filter(|real| self.inner.is_dir(real))
                {
                    Some(real) => self.inner.status(&real)?,
                    None => virtual_dir_status(),
                },
            );
        }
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
        if !self.is_dir(&dir) {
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
        if self.map.is_confined() {
            let program = request.argv.first().cloned().unwrap_or_default();
            self.escaped.borrow_mut().insert(program.clone());
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{program}: a confined step runs no programs"),
            ));
        }
        let mut request = request.clone();
        let cwd = self.virtual_path(request.cwd.as_deref().unwrap_or("."));
        for (index, argument) in request.argv.iter_mut().enumerate() {
            if index == 0 && argument.contains('/') {
                // The program, found from the directory it runs in; one
                // the machine has outside the tree is run as it is.
                let program = normpath(&join(&[cwd.clone(), argument.clone()]));
                *argument = self.map.real(&program);
            } else if argument.starts_with('/')
                && let Some(real) = self.map.lookup(argument)
            {
                *argument = real;
            }
        }
        request.cwd = Some(self.map.real(&cwd));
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
