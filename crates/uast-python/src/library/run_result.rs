/// How a program the [`Environment`](crate::Environment) ran ended.
#[derive(Debug, Clone, Default)]
pub struct RunResult {
    /// The exit status, or minus the signal that ended it.
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}
