use super::*;

/// A `Command` being built.
pub struct CommandValue {
    pub program: String,
    pub args: RefCell<Vec<String>>,
    /// Variables it sets (`Some`) and removes (`None`).
    pub env: RefCell<Vec<(String, Option<String>)>>,
    pub clear: RefCell<bool>,
    pub cwd: RefCell<Option<PathBuf>>,
    /// How its standard output and error are set up (`Stdio::piped()`,
    /// `null`, `inherit`), when the program says.
    pub stdout: RefCell<Option<String>>,
    pub stderr: RefCell<Option<String>>,
}
