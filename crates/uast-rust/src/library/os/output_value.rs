use super::*;

/// `Output`: how a child ended and what it printed.
pub struct OutputValue {
    pub status: Value,
    pub stdout: Value,
    pub stderr: Value,
}
