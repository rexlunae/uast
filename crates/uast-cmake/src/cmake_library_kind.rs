use uast_build::TargetKind;

/// The kind of library `add_library` declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmakeLibraryKind {
    Static,
    Shared,
    Module,
    Object,
    Interface,
}

impl CmakeLibraryKind {
    /// The kind a keyword names, if it is one.
    pub(crate) fn from_keyword(keyword: &str) -> Option<Self> {
        match keyword.to_ascii_uppercase().as_str() {
            "STATIC" => Some(Self::Static),
            "SHARED" => Some(Self::Shared),
            "MODULE" => Some(Self::Module),
            "OBJECT" => Some(Self::Object),
            "INTERFACE" => Some(Self::Interface),
            _ => None,
        }
    }

    /// The build-graph target kind this library makes.
    pub(crate) fn target_kind(self) -> TargetKind {
        match self {
            Self::Static => TargetKind::StaticLibrary,
            Self::Shared => TargetKind::SharedLibrary,
            Self::Module => TargetKind::LoadableModule,
            Self::Object => TargetKind::SourceSet,
            Self::Interface => TargetKind::Group,
        }
    }
}
