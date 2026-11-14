use crate::Error;
use uast_build::{BuildGraph, PlatformNames};

/// What one evaluation of a GN build gives: its build graph, or why it
/// stopped, and the platforms the files it read name either way.
#[derive(Debug)]
pub struct Evaluation {
    /// The build graph, or the error the evaluation stopped on.
    pub graph: Result<BuildGraph, Error>,
    /// The platforms the files read declare, with the one evaluated for
    /// where the evaluation got far enough to know it.
    pub platforms: PlatformNames,
}
