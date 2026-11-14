use crate::Error;
use uast_build::{BuildGraph, PlatformNames};

/// What one evaluation of a GN build gives: its build graph, or why it
/// stopped with the platforms the files it read before stopping name.
#[derive(Debug)]
pub enum Evaluation {
    /// The build graph, whose `platforms` are the ones its files name.
    Done(BuildGraph),
    /// The error the evaluation stopped on.
    Stopped {
        error: Error,
        /// The platforms the files read declare, with the one evaluated for
        /// as far as it was known.
        platforms: PlatformNames,
    },
}

impl Evaluation {
    /// The platforms the files read name, whether or not it finished.
    pub fn platforms(&self) -> &PlatformNames {
        match self {
            Self::Done(graph) => &graph.platforms,
            Self::Stopped { platforms, .. } => platforms,
        }
    }

    /// The build graph, or the error the evaluation stopped on.
    pub fn into_graph(self) -> Result<BuildGraph, Error> {
        match self {
            Self::Done(graph) => Ok(graph),
            Self::Stopped { error, .. } => Err(error),
        }
    }
}
