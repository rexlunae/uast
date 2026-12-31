use crate::cmake_argument::CmakeArgument;

/// One command invocation read from a `CMakeLists.txt` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CmakeCommand {
    /// The command's name, as written.
    pub name: String,
    /// Its arguments, with comments and line continuations removed. Each
    /// argument keeps whether it was quoted and may be the empty string.
    pub arguments: Vec<CmakeArgument>,
}
