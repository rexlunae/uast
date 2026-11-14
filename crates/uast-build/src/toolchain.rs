/// How a toolchain compiles: the command lines it runs, as the build system
/// writes them (GN: with `{{source}}` and other placeholders), relative to
/// the build directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Toolchain {
    /// The C compile command.
    pub c: Option<String>,
    /// The C++ compile command.
    pub cxx: Option<String>,
    /// The command that compiles assembly.
    pub asm: Option<String>,
}
