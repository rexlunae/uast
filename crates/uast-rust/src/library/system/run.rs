use super::*;

/// A program for the [`System`] to run.
#[derive(Debug, Clone, Default)]
pub struct Run {
    pub program: String,
    pub args: Vec<String>,
    /// The whole environment it runs with.
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    pub stdin: Option<Vec<u8>>,
}
