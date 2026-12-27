/// What the compiler says about itself under `flags`, run in `directory`:
/// its predefined macros, its search directories, and which of the headers
/// it is told to force in it could not find.
pub(crate) struct ProbeOutput {
    /// What the compiler said: its predefined macros and search directories.
    pub output: std::process::Output,
    /// The command line that produced `output`: the build's own, with the
    /// forced headers the compiler could not find taken off.
    pub flags: Vec<String>,
    /// Those headers, in the order the build forces them in.
    pub dropped: Vec<String>,
}
