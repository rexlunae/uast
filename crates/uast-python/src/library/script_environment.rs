use crate::library::path_module::{join, normpath};
use crate::library::{
    Captured, Environment, InputWanted, Programs, RealEnvironment, RunInput, RunRequest, RunResult,
};
use std::cell::RefCell;
use std::io;
use std::path::Path;
use std::rc::Rc;

/// The machine, seen by a script run in-process: relative paths are taken
/// from the script's own working directory rather than the process's, a
/// change of directory moves only the script, and what it prints is kept
/// rather than written out.
#[derive(Clone)]
pub struct ScriptEnvironment {
    /// Opt in only on a dedicated worker thread. Linux filesystem-context
    /// isolation lasts for that thread's lifetime, beyond this script run.
    pub native_directory_isolation: bool,
    dir: String,
    /// What the script wrote to standard output and to standard error.
    pub printed: Rc<RefCell<(String, String)>>,
    /// Programs the caller runs itself, asked before the system is.
    pub programs: Option<Rc<dyn Programs>>,
    /// The environment variables the script starts with, or `None` for the
    /// process's own. Programs it runs inherit these unless it names others.
    pub variables: Option<Vec<(String, String)>>,
}

impl std::fmt::Debug for ScriptEnvironment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptEnvironment")
            .field("dir", &self.dir)
            .field(
                "native_directory_isolation",
                &self.native_directory_isolation,
            )
            .field("printed", &self.printed)
            .field("programs", &self.programs.is_some())
            .field("variables", &self.variables)
            .finish()
    }
}

impl ScriptEnvironment {
    /// An environment whose working directory is `dir`.
    pub fn new(dir: &str) -> Self {
        Self {
            native_directory_isolation: false,
            dir: normpath(&absolute(
                &std::env::current_dir()
                    .map_or_else(|_| "/".into(), |d| d.to_string_lossy().into_owned()),
                dir,
            )),
            printed: Rc::default(),
            programs: None,
            variables: None,
        }
    }

    fn at(&self, path: &str) -> String {
        absolute(&self.dir, path)
    }
}

/// `path` taken from `dir` when it is relative. Nothing is collapsed: the
/// system follows a link before a `..` after it, so `link/..` need not be
/// where it would be read as text.
fn absolute(dir: &str, path: &str) -> String {
    if Path::new(path).is_absolute() {
        path.to_string()
    } else {
        join(&[dir.to_string(), path.to_string()])
    }
}

impl Captured for ScriptEnvironment {
    fn printed(&self) -> Rc<RefCell<(String, String)>> {
        self.printed.clone()
    }
}

impl Environment for ScriptEnvironment {
    fn native_directory_isolation(&self) -> bool {
        self.native_directory_isolation
    }
    fn native_libraries(&self) -> bool {
        true
    }
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        RealEnvironment.read(&self.at(path))
    }
    fn write(&mut self, path: &str, contents: &[u8], append: bool) -> io::Result<()> {
        RealEnvironment.write(&self.at(path), contents, append)
    }
    fn write_own(
        &mut self,
        path: &str,
        contents: &[u8],
        append: bool,
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        RealEnvironment.write_own(&self.at(path), contents, append, made)
    }
    fn write_at(&mut self, path: &str, at: u64, contents: &[u8]) -> io::Result<()> {
        RealEnvironment.write_at(&self.at(path), at, contents)
    }
    fn write_own_at(
        &mut self,
        path: &str,
        at: u64,
        contents: &[u8],
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        RealEnvironment.write_own_at(&self.at(path), at, contents, made)
    }
    fn create_new(&mut self, path: &str) -> io::Result<Option<(u64, u64)>> {
        RealEnvironment.create_new(&self.at(path))
    }
    fn exists(&mut self, path: &str) -> bool {
        RealEnvironment.exists(&self.at(path))
    }
    fn is_dir(&mut self, path: &str) -> bool {
        RealEnvironment.is_dir(&self.at(path))
    }
    fn is_executable(&mut self, path: &str) -> bool {
        RealEnvironment.is_executable(&self.at(path))
    }
    fn mode(&mut self, path: &str) -> io::Result<u32> {
        RealEnvironment.mode(&self.at(path))
    }
    fn access(&mut self, path: &str, mode: u32, follow: bool, effective: bool) -> bool {
        RealEnvironment.access(&self.at(path), mode, follow, effective)
    }
    fn is_link(&mut self, path: &str) -> bool {
        RealEnvironment.is_link(&self.at(path))
    }
    fn read_link(&mut self, path: &str) -> io::Result<String> {
        RealEnvironment.read_link(&self.at(path))
    }
    fn symlink(&mut self, target: &str, path: &str) -> io::Result<()> {
        RealEnvironment.symlink(target, &self.at(path))
    }
    fn set_mode(&mut self, path: &str, mode: u32) -> io::Result<()> {
        RealEnvironment.set_mode(&self.at(path), mode)
    }
    fn copy_mode(&mut self, from: &str, to: &str) -> io::Result<()> {
        RealEnvironment.copy_mode(&self.at(from), &self.at(to))
    }
    fn copy_times(&mut self, from: &str, to: &str) -> io::Result<()> {
        RealEnvironment.copy_times(&self.at(from), &self.at(to))
    }
    fn create_file(&mut self, path: &str, mode: u32, exclusive: bool) -> io::Result<()> {
        RealEnvironment.create_file(&self.at(path), mode, exclusive)
    }
    fn set_times(&mut self, path: &str, accessed: f64, modified: f64) -> io::Result<()> {
        RealEnvironment.set_times(&self.at(path), accessed, modified)
    }
    fn set_times_ns(&mut self, path: &str, accessed: i128, modified: i128) -> io::Result<()> {
        RealEnvironment.set_times_ns(&self.at(path), accessed, modified)
    }
    fn list_dir(&mut self, path: &str) -> io::Result<Vec<String>> {
        RealEnvironment.list_dir(&self.at(path))
    }
    fn make_dir(&mut self, path: &str) -> io::Result<()> {
        RealEnvironment.make_dir(&self.at(path))
    }
    fn remove(&mut self, path: &str) -> io::Result<()> {
        RealEnvironment.remove(&self.at(path))
    }
    fn remove_dir(&mut self, path: &str) -> io::Result<()> {
        RealEnvironment.remove_dir(&self.at(path))
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        RealEnvironment.rename(&self.at(from), &self.at(to))
    }
    fn modified(&mut self, path: &str) -> io::Result<f64> {
        RealEnvironment.modified(&self.at(path))
    }
    fn status(&mut self, path: &str) -> io::Result<crate::library::FileStatus> {
        RealEnvironment.status(&self.at(path))
    }
    fn variables(&mut self) -> Vec<(String, String)> {
        match &self.variables {
            Some(variables) => {
                // In name order, as the environment's variables always are.
                let mut variables = variables.clone();
                variables.sort_by(|a, b| a.0.cmp(&b.0));
                variables
            }
            None => RealEnvironment.variables(),
        }
    }
    fn current_dir(&mut self) -> String {
        self.dir.clone()
    }
    fn set_current_dir(&mut self, path: &str) -> io::Result<()> {
        let dir = self.at(path);
        if !Path::new(&dir).is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no such directory: {dir}"),
            ));
        }
        // The directory the system would be in, as getcwd() names it:
        // links followed, so a later relative path starts where it should.
        self.dir = std::fs::canonicalize(&dir)
            .map_or_else(|_| normpath(&dir), |d| d.to_string_lossy().into_owned());
        Ok(())
    }
    fn now(&mut self) -> f64 {
        RealEnvironment.now()
    }
    fn cpu_count(&mut self) -> usize {
        RealEnvironment.cpu_count()
    }
    fn run(&mut self, request: &RunRequest) -> io::Result<RunResult> {
        let mut request = request.clone();
        let cwd = self.at(request.cwd.as_deref().unwrap_or("."));
        // A program named by a relative path is found from the directory
        // the program runs in, as the system would find it.
        if let Some(program) = request.file_mut()
            && program.contains('/')
        {
            *program = absolute(&cwd, program);
        }
        request.cwd = Some(cwd);
        // The script's input is what this says it is, not the process's:
        // a program that reads on from it reads what is left of that.
        if request.input == RunInput::Inherited {
            request.input = RunInput::Given(self.input(InputWanted::All));
        }
        // A program the script runs without naming an environment inherits
        // the script's, which need not be the process's.
        if request.variables.is_none() {
            request.variables.clone_from(&self.variables);
        }
        if let Some(programs) = &self.programs
            && let Some(ran) = programs.clone().run(&request)
        {
            return ran;
        }
        RealEnvironment.run(&request)
    }
    fn output(&mut self, error: bool, text: &str) {
        let mut printed = self.printed.borrow_mut();
        if error {
            printed.1.push_str(text);
        } else {
            printed.0.push_str(text);
        }
    }
}
