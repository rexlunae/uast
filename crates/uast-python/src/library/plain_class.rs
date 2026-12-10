//! The classes the host makes with no members of their own.

/// One of Python's types that is no class here, stood for by a class of
/// the host's own with no members of its own (but for `module` and
/// `PathLike`), made once and shown under its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PlainClass {
    /// `types.ModuleType`.
    Module,
    /// What `dict.keys()` and the other views are.
    DictKeys,
    /// `os.PathLike`.
    PathLike,
    /// A traceback object's.
    Traceback,
    /// A frame's.
    Frame,
    /// A code object's.
    Code,
    /// `os._walk_symlinks_as_files`.
    WalkSymlinksAsFiles,
}

impl PlainClass {
    /// The class's name, as it is shown.
    pub(crate) fn name(self) -> &'static str {
        match self {
            PlainClass::Module => "module",
            PlainClass::DictKeys => "dict_keys",
            PlainClass::PathLike => "PathLike",
            PlainClass::Traceback => "traceback",
            PlainClass::Frame => "frame",
            PlainClass::Code => "code",
            PlainClass::WalkSymlinksAsFiles => "_walk_symlinks_as_files",
        }
    }
}

impl std::fmt::Display for PlainClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}
