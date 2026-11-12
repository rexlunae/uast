/// A program the build runs to write files: what it runs, with what
/// arguments, reading what and writing what.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Action {
    /// The script or program, relative to the root.
    pub script: String,
    /// Its arguments, as the build gives them (paths relative to the build
    /// directory). For a per-source action they hold the build system's
    /// placeholders for the source.
    pub args: Vec<String>,
    /// Files it reads besides its sources.
    pub inputs: Vec<String>,
    /// Sources it runs over, once each, for a per-source action.
    pub sources: Vec<String>,
    /// Files it writes.
    pub outputs: Vec<String>,
    /// The file it writes the files it read into, for the build to track.
    pub depfile: Option<String>,
    /// What the build writes to a file for it before it runs, one item
    /// after another separated by spaces, when it is given the file's name
    /// as an argument (GN: `response_file_contents` and
    /// `{{response_file_name}}`).
    pub response_file_contents: Option<Vec<String>>,
}
