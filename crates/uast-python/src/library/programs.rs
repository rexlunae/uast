use crate::library::{RunRequest, RunResult};
use std::io;

/// Programs a script runs that the caller answers itself, in place of
/// starting them: a build runs its own tools in-process this way. Asked
/// about each program a script runs (with its working directory made
/// absolute and a relative program path taken from it), it answers with
/// what the program did, or `None` to leave the program to the system.
pub trait Programs {
    fn run(&mut self, request: &RunRequest) -> Option<io::Result<RunResult>>;
}
