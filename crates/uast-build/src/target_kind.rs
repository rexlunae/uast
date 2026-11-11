use std::fmt;

/// What a target makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TargetKind {
    /// A program.
    Executable,
    /// A library linked at run time.
    SharedLibrary,
    /// A library linked into what uses it.
    StaticLibrary,
    /// Compiled sources linked into what uses them, with no library of
    /// their own (GN `source_set`, an object library).
    SourceSet,
    /// A library loaded at run time by name (a plugin).
    LoadableModule,
    /// A Rust library.
    RustLibrary,
    /// A Rust procedural macro.
    RustProcMacro,
    /// A name for other targets, building nothing itself.
    Group,
    /// Runs a program that writes the target's outputs.
    Action,
    /// Runs a program once for each source, each run writing its outputs.
    ActionForEach,
    /// Copies files.
    Copy,
    /// Writes a file whose contents the build description gives.
    GeneratedFile,
    /// Data for an application bundle.
    BundleData,
    /// An application bundle.
    CreateBundle,
}

impl TargetKind {
    /// Every kind, in declaration order.
    pub const ALL: [Self; 14] = [
        Self::Executable,
        Self::SharedLibrary,
        Self::StaticLibrary,
        Self::SourceSet,
        Self::LoadableModule,
        Self::RustLibrary,
        Self::RustProcMacro,
        Self::Group,
        Self::Action,
        Self::ActionForEach,
        Self::Copy,
        Self::GeneratedFile,
        Self::BundleData,
        Self::CreateBundle,
    ];

    /// The kind's name, as GN spells its target function.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Executable => "executable",
            Self::SharedLibrary => "shared_library",
            Self::StaticLibrary => "static_library",
            Self::SourceSet => "source_set",
            Self::LoadableModule => "loadable_module",
            Self::RustLibrary => "rust_library",
            Self::RustProcMacro => "rust_proc_macro",
            Self::Group => "group",
            Self::Action => "action",
            Self::ActionForEach => "action_foreach",
            Self::Copy => "copy",
            Self::GeneratedFile => "generated_file",
            Self::BundleData => "bundle_data",
            Self::CreateBundle => "create_bundle",
        }
    }

    /// The kind named `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Whether the target compiles its sources into code.
    pub const fn compiles(self) -> bool {
        matches!(
            self,
            Self::Executable
                | Self::SharedLibrary
                | Self::StaticLibrary
                | Self::SourceSet
                | Self::LoadableModule
                | Self::RustLibrary
                | Self::RustProcMacro
        )
    }

    /// Whether the target writes files the build's other steps can read.
    pub const fn generates(self) -> bool {
        matches!(
            self,
            Self::Action | Self::ActionForEach | Self::Copy | Self::GeneratedFile
        )
    }
}

impl fmt::Display for TargetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
