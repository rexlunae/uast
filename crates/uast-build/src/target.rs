use crate::{Action, TargetKind};

/// One target of a build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// What it makes.
    pub kind: TargetKind,
    /// The toolchain it is built with, by label.
    pub toolchain: String,
    /// Sources, relative to the root.
    pub sources: Vec<String>,
    /// Headers it offers to the targets that use it.
    pub public: Vec<String>,
    /// Targets it uses, by label.
    pub deps: Vec<String>,
    /// Targets it uses and passes on to whatever uses it.
    pub public_deps: Vec<String>,
    /// Targets needed only when it runs.
    pub data_deps: Vec<String>,
    /// Targets built before it only to generate its inputs.
    pub gen_deps: Vec<String>,
    /// Targets that check it and must succeed with it.
    pub validations: Vec<String>,
    /// Preprocessor definitions (`NAME` or `NAME=value`), its own and its
    /// configurations', in the order the compiler sees them.
    pub defines: Vec<String>,
    /// Include directories, relative to the root, in search order.
    pub include_dirs: Vec<String>,
    /// Compiler flags for every language, as the compiler is given them.
    pub cflags: Vec<String>,
    /// Compiler flags for C only.
    pub cflags_c: Vec<String>,
    /// Compiler flags for C++ only.
    pub cflags_cc: Vec<String>,
    /// Assembler flags: what the build gives the tool that compiles its
    /// assembly, in place of the compiler flags.
    pub asmflags: Vec<String>,
    /// Rust compiler flags.
    pub rustflags: Vec<String>,
    /// Files it writes that other targets can read, relative to the root.
    pub outputs: Vec<String>,
    /// The program it runs, for a target that generates files by running one.
    pub action: Option<Action>,
    /// The text it writes to its one output, for a target whose output the
    /// build description gives outright (GN's `generated_file`).
    pub contents: Option<String>,
    /// The file a Rust target's crate starts from, relative to the root
    /// (GN's `crate_root`), when the build names one.
    pub crate_root: Option<String>,
    /// The name a Rust target's crate is known by to the crates that
    /// depend on it (GN's `crate_name`), when the build names one other
    /// than the target's own.
    pub crate_name: Option<String>,
    /// The name its linked output is given (GN's `output_name`), when the
    /// build names one other than the target's own.
    pub output_name: Option<String>,
}

impl Target {
    /// An empty target of `kind` built with `toolchain`.
    pub fn new(kind: TargetKind, toolchain: impl Into<String>) -> Self {
        Self {
            kind,
            toolchain: toolchain.into(),
            sources: vec![],
            public: vec![],
            deps: vec![],
            public_deps: vec![],
            data_deps: vec![],
            gen_deps: vec![],
            validations: vec![],
            defines: vec![],
            include_dirs: vec![],
            cflags: vec![],
            cflags_c: vec![],
            cflags_cc: vec![],
            asmflags: vec![],
            rustflags: vec![],
            outputs: vec![],
            action: None,
            contents: None,
            crate_root: None,
            crate_name: None,
            output_name: None,
        }
    }

    /// The targets it is linked or generated with: its dependencies, public
    /// and private, and the ones that generate its inputs or check it.
    pub fn linked(&self) -> impl Iterator<Item = &String> {
        self.public_deps
            .iter()
            .chain(&self.deps)
            .chain(&self.gen_deps)
            .chain(&self.validations)
    }
}
