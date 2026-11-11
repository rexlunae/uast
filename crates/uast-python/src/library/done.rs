use uast_eval::Value;

/// A program that ran: its command, status and captured output.
pub(crate) struct Done {
    pub args: Value,
    pub status: i32,
    pub stdout: Value,
    pub stderr: Value,
}
