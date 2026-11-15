use crate::library::{RunRequest, RunResult};
use std::io;

/// Programs a script runs that the caller answers itself, in place of
/// starting them: a build runs its own tools in-process this way. Asked
/// about each program a script runs (with its working directory made
/// absolute and a relative program path taken from it), it answers with
/// what the program did, or `None` to leave the program to the system.
/// The program is the request's [`file`](RunRequest::file), which `exec`
/// names apart from `argv[0]`.
///
/// It is shared, not borrowed exclusively, while it answers: a program it
/// answers may be a script run with the same hook, whose own programs ask
/// it again. A hook that keeps state keeps it behind its own cell.
pub trait Programs {
    fn run(&self, request: &RunRequest) -> Option<io::Result<RunResult>>;
}
