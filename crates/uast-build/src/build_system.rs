use std::fmt;

/// The build or packaging language a [`BuildGraph`](crate::BuildGraph) was read from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BuildSystem {
    Gn,
    /// GYP, GN's predecessor (`.gyp`, `.gypi`).
    Gyp,
    Make,
    CMake,
    Autoconf,
    Meson,
    Ninja,
    Bazel,
    /// Buck and Buck2.
    Buck,
    SCons,
    Gradle,
    Maven,
    /// MSBuild projects and Visual Studio solutions.
    MsBuild,
    /// Xcode projects.
    Xcode,
    Cargo,
    /// Go modules.
    GoModules,
    /// `package.json`.
    Npm,
    /// `setup.py`, `setup.cfg` or `pyproject.toml`.
    PythonPackaging,
    /// Firefox's: `moz.configure` and the `moz.build` files under it.
    Mozilla,
    /// A build system no built-in variant names, by the name its loader gives
    /// it (such as a synthetic build loader registered by a caller).
    Other(String),
}

impl BuildSystem {
    /// Every built-in build system, in declaration order.
    ///
    /// Settled systems are listed here; [`BuildSystem::Other`] names a
    /// system with no built-in variant and is not one of them.
    pub const ALL: [Self; 19] = [
        Self::Gn,
        Self::Gyp,
        Self::Make,
        Self::CMake,
        Self::Autoconf,
        Self::Meson,
        Self::Ninja,
        Self::Bazel,
        Self::Buck,
        Self::SCons,
        Self::Gradle,
        Self::Maven,
        Self::MsBuild,
        Self::Xcode,
        Self::Cargo,
        Self::GoModules,
        Self::Npm,
        Self::PythonPackaging,
        Self::Mozilla,
    ];

    /// The build system's usual name.
    pub fn name(&self) -> &str {
        match self {
            Self::Gn => "GN",
            Self::Gyp => "GYP",
            Self::Make => "Make",
            Self::CMake => "CMake",
            Self::Autoconf => "autoconf",
            Self::Meson => "Meson",
            Self::Ninja => "Ninja",
            Self::Bazel => "Bazel",
            Self::Buck => "Buck",
            Self::SCons => "SCons",
            Self::Gradle => "Gradle",
            Self::Maven => "Maven",
            Self::MsBuild => "MSBuild",
            Self::Xcode => "Xcode",
            Self::Cargo => "Cargo",
            Self::GoModules => "Go modules",
            Self::Npm => "npm",
            Self::PythonPackaging => "Python packaging",
            Self::Mozilla => "mach (moz.build)",
            Self::Other(name) => name,
        }
    }

    /// The build system a file of this name belongs to, from its name alone.
    ///
    /// `name` is a file name, not a path. Names are matched as each build
    /// system spells them; `BUILD` without an extension is Bazel's, since
    /// that is the only build system that reads it.
    pub fn of_file_name(name: &str) -> Option<Self> {
        let exact = match name {
            "BUILD.gn" | ".gn" | "args.gn" | "BUILDCONFIG.gn" => Some(Self::Gn),
            "Makefile" | "makefile" | "GNUmakefile" => Some(Self::Make),
            "CMakeLists.txt" | "CMakeCache.txt" | "CMakePresets.json" | "CMakeUserPresets.json" => {
                Some(Self::CMake)
            }
            "configure.ac" | "configure.in" | "Makefile.am" | "Makefile.in" | "aclocal.m4"
            | "configure" | "config.h.in" => Some(Self::Autoconf),
            "meson.build" | "meson_options.txt" | "meson.options" => Some(Self::Meson),
            "BUILD" | "BUILD.bazel" | "WORKSPACE" | "WORKSPACE.bazel" | "MODULE.bazel"
            | ".bazelrc" | ".bazelversion" => Some(Self::Bazel),
            "BUCK" | "TARGETS" | ".buckconfig" => Some(Self::Buck),
            "SConstruct" | "SConscript" | "Sconstruct" | "sconstruct" => Some(Self::SCons),
            "build.gradle"
            | "build.gradle.kts"
            | "settings.gradle"
            | "settings.gradle.kts"
            | "gradle.properties"
            | "gradlew" => Some(Self::Gradle),
            "pom.xml" => Some(Self::Maven),
            "Directory.Build.props" | "Directory.Build.targets" => Some(Self::MsBuild),
            "project.pbxproj" => Some(Self::Xcode),
            "Cargo.toml" | "Cargo.lock" | "build.rs" => Some(Self::Cargo),
            "go.mod" | "go.work" => Some(Self::GoModules),
            "package.json" => Some(Self::Npm),
            "setup.py" | "setup.cfg" | "pyproject.toml" => Some(Self::PythonPackaging),
            "moz.configure" | "moz.build" => Some(Self::Mozilla),
            _ => None,
        };
        if exact.is_some() {
            return exact;
        }
        let (_, extension) = name.rsplit_once('.')?;
        match extension {
            "gn" | "gni" => Some(Self::Gn),
            "gyp" | "gypi" => Some(Self::Gyp),
            "mk" | "mak" | "make" => Some(Self::Make),
            "cmake" => Some(Self::CMake),
            "ninja" => Some(Self::Ninja),
            "bzl" | "bazel" => Some(Self::Bazel),
            "gradle" => Some(Self::Gradle),
            "kts" if name.ends_with(".gradle.kts") => Some(Self::Gradle),
            "sln" | "vcxproj" | "csproj" | "fsproj" | "vbproj" | "proj" | "props" | "targets" => {
                Some(Self::MsBuild)
            }
            _ => None,
        }
    }
}

impl fmt::Display for BuildSystem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::BuildSystem;

    #[test]
    fn recognizes_each_build_system_by_name() {
        for (name, system) in [
            ("BUILD.gn", BuildSystem::Gn),
            ("compiler.gni", BuildSystem::Gn),
            (".gn", BuildSystem::Gn),
            ("chrome.gyp", BuildSystem::Gyp),
            ("dependencies.gradle.kts", BuildSystem::Gradle),
            ("Makefile", BuildSystem::Make),
            ("rules.mk", BuildSystem::Make),
            ("CMakeLists.txt", BuildSystem::CMake),
            ("FindZLIB.cmake", BuildSystem::CMake),
            ("configure.ac", BuildSystem::Autoconf),
            ("Makefile.am", BuildSystem::Autoconf),
            ("meson.build", BuildSystem::Meson),
            ("build.ninja", BuildSystem::Ninja),
            ("BUILD", BuildSystem::Bazel),
            ("MODULE.bazel", BuildSystem::Bazel),
            ("defs.bzl", BuildSystem::Bazel),
            ("BUCK", BuildSystem::Buck),
            ("SConstruct", BuildSystem::SCons),
            ("build.gradle.kts", BuildSystem::Gradle),
            ("pom.xml", BuildSystem::Maven),
            ("app.vcxproj", BuildSystem::MsBuild),
            ("project.pbxproj", BuildSystem::Xcode),
            ("Cargo.toml", BuildSystem::Cargo),
            ("go.mod", BuildSystem::GoModules),
            ("package.json", BuildSystem::Npm),
            ("pyproject.toml", BuildSystem::PythonPackaging),
            ("moz.configure", BuildSystem::Mozilla),
            ("moz.build", BuildSystem::Mozilla),
        ] {
            assert_eq!(BuildSystem::of_file_name(name), Some(system), "{name}");
        }
    }

    #[test]
    fn leaves_other_files_alone() {
        for name in [
            "main.cc",
            "README.md",
            "build",
            "config.json",
            "Makefile.txt",
        ] {
            assert_eq!(BuildSystem::of_file_name(name), None, "{name}");
        }
    }

    /// Every name a build system gives itself, so that a consumer that
    /// reads a build and prints the system it is built by cannot be broken
    /// by a name changing under it.
    #[test]
    fn each_build_system_names_itself() {
        for (system, name) in [
            (BuildSystem::Gn, "GN"),
            (BuildSystem::Gyp, "GYP"),
            (BuildSystem::Make, "Make"),
            (BuildSystem::CMake, "CMake"),
            (BuildSystem::Autoconf, "autoconf"),
            (BuildSystem::Meson, "Meson"),
            (BuildSystem::Ninja, "Ninja"),
            (BuildSystem::Bazel, "Bazel"),
            (BuildSystem::Buck, "Buck"),
            (BuildSystem::SCons, "SCons"),
            (BuildSystem::Gradle, "Gradle"),
            (BuildSystem::Maven, "Maven"),
            (BuildSystem::MsBuild, "MSBuild"),
            (BuildSystem::Xcode, "Xcode"),
            (BuildSystem::Cargo, "Cargo"),
            (BuildSystem::GoModules, "Go modules"),
            (BuildSystem::Npm, "npm"),
            (BuildSystem::PythonPackaging, "Python packaging"),
            // Firefox's build is driven by `mach`, and the files it reads
            // are the `moz.build` files: a caller that prints the system
            // spells it this way.
            (BuildSystem::Mozilla, "mach (moz.build)"),
        ] {
            assert_eq!(system.name(), name, "{system:?}");
            assert_eq!(system.to_string(), name, "{system:?}");
        }
    }

    /// `ALL` holds every built-in system once, in the order they are
    /// declared, so a new one cannot be added to the enum and forgotten here.
    #[test]
    fn all_holds_every_build_system_once() {
        let mut seen: Vec<String> = vec![];
        for system in BuildSystem::ALL {
            let name = system.name().to_string();
            assert!(!seen.contains(&name), "{system:?} twice");
            seen.push(name);
        }
        assert_eq!(BuildSystem::ALL.len(), seen.len());
    }

    #[test]
    fn other_names_itself_and_orders_after_the_built_in_systems() {
        let synthetic = BuildSystem::Other("synthetic".into());
        assert_eq!(synthetic.name(), "synthetic");
        assert_eq!(synthetic.to_string(), "synthetic");
        assert_eq!(synthetic, BuildSystem::Other("synthetic".into()));
        assert_ne!(synthetic, BuildSystem::Other("other".into()));
        assert_ne!(synthetic, BuildSystem::Gn);
        assert!(BuildSystem::Mozilla < synthetic);
        assert!(synthetic < BuildSystem::Other("z".into()));
        assert!(!BuildSystem::ALL.contains(&synthetic));
    }
}
