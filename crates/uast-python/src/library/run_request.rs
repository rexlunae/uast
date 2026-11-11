/// A program for the [`Environment`](crate::Environment) to run.
#[derive(Debug, Clone, Default)]
pub struct RunRequest {
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    pub input: Option<Vec<u8>>,
    /// The whole environment, or `None` to inherit it.
    pub variables: Option<Vec<(String, String)>>,
}
