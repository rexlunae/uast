use uast_build::TargetKind;

/// The target type the CMake File API writes for a codemodel target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmakeTargetType {
    Executable,
    StaticLibrary,
    SharedLibrary,
    ModuleLibrary,
    ObjectLibrary,
    InterfaceLibrary,
    Utility,
    Unknown,
}

impl CmakeTargetType {
    /// Reads the File API's spelling of a target type.
    pub(crate) fn from_name(name: &str) -> Self {
        match name.to_ascii_uppercase().as_str() {
            "EXECUTABLE" => Self::Executable,
            "STATIC_LIBRARY" => Self::StaticLibrary,
            "SHARED_LIBRARY" => Self::SharedLibrary,
            "MODULE_LIBRARY" => Self::ModuleLibrary,
            "OBJECT_LIBRARY" => Self::ObjectLibrary,
            "INTERFACE_LIBRARY" => Self::InterfaceLibrary,
            "UTILITY" => Self::Utility,
            _ => Self::Unknown,
        }
    }

    /// The build-graph target kind this type makes.
    pub(crate) fn target_kind(self) -> TargetKind {
        match self {
            Self::Executable => TargetKind::Executable,
            Self::StaticLibrary => TargetKind::StaticLibrary,
            Self::SharedLibrary => TargetKind::SharedLibrary,
            Self::ModuleLibrary => TargetKind::LoadableModule,
            Self::ObjectLibrary => TargetKind::SourceSet,
            Self::InterfaceLibrary | Self::Utility => TargetKind::Group,
            Self::Unknown => TargetKind::SourceSet,
        }
    }
}
