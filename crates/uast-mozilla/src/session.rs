/// One thing a configured build's session gives that a `backend.mk` read on
/// its own does not: what every unit of Firefox is compiled with, which the
/// export's own files hold rather than the per-directory fragments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Session {
    /// The configuration header every unit is forced to include
    /// (`-include mozilla-config.h`), which is where the options become
    /// macros.
    ConfigHeader,
    /// The compiler the build was configured with (`CXX`), which a
    /// `backend.mk` does not repeat for every directory.
    Compiler,
    /// The flags every unit is configured with (`COMPUTED_CXXFLAGS`: the
    /// options' `-D` and `-I`, and the forced include).
    Flags,
}

impl Session {
    /// What the session gives, as a progress log names it.
    pub fn label(self) -> &'static str {
        match self {
            Session::ConfigHeader => "the configuration header every unit is forced to include",
            Session::Compiler => "the compiler the build was configured with",
            Session::Flags => "the flags every unit is configured with",
        }
    }
}
