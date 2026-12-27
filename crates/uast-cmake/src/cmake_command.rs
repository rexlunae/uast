/// One command invocation read from a `CMakeLists.txt` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CmakeCommand {
    /// The command's name, as written.
    pub name: String,
    /// Its arguments, with comments, quotes and line continuations removed.
    pub arguments: Vec<String>,
}
