use std::fmt;

/// The build or packaging language a [`BuildGraph`](crate::BuildGraph) was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BuildSystem {
    Gn,
    Make,
    CMake,
    Autoconf,
    Meson,
    Bazel,
    Cargo,
    /// `package.json`.
    Npm,
    /// `setup.py`, `setup.cfg` or `pyproject.toml`.
    PythonPackaging,
}

impl BuildSystem {
    /// The build system's usual name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gn => "GN",
            Self::Make => "Make",
            Self::CMake => "CMake",
            Self::Autoconf => "autoconf",
            Self::Meson => "Meson",
            Self::Bazel => "Bazel",
            Self::Cargo => "Cargo",
            Self::Npm => "npm",
            Self::PythonPackaging => "Python packaging",
        }
    }
}

impl fmt::Display for BuildSystem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
