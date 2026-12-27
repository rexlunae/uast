/// What one `backend.mk` says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Backend {
    /// The source directory it describes, when it says so (`srcdir`),
    /// relative to the source root.
    pub directory: Option<String>,
    /// The sources it compiles (`CPPSRCS`, `CSRCS`, `SOURCES`, ...), as the
    /// build writes them.
    pub sources: Vec<String>,
    /// The unified translation units it compiles in place of its sources
    /// (`UNIFIED_CPPSRCS`, `UNIFIED_CSRCS`), by name.
    pub unified: Vec<String>,
    /// The headers it exports (`EXPORTS`), relative to its directory.
    pub exports: Vec<String>,
    /// The objects it links (`OBJS`), as the build writes them.
    pub links: Vec<String>,
    /// The objects it compiles, by name.
    pub objects: Vec<String>,
    /// The definitions it compiles with (`DEFINES`).
    pub defines: Vec<String>,
    /// The include directories (`LOCAL_INCLUDES`), as written, each as the
    /// compiler takes it: an option (`-Ifoo`) or a bare path.
    pub include_dirs: Vec<String>,
    /// What every source is compiled with, whatever the language
    /// (`CXXFLAGS` and `CFLAGS` together).
    pub flags: Vec<String>,
    /// What C++ sources are compiled with, in place of `flags`
    /// (`COMPUTED_CXXFLAGS`).
    pub flags_cpp: Vec<String>,
    /// What C sources are compiled with, in place of `flags`
    /// (`COMPUTED_CFLAGS`).
    pub flags_c: Vec<String>,
    /// Whether `flags_cpp` was written, so that it is used in place of
    /// `flags` even when it is empty.
    pub cpp_flags_written: bool,
    /// Whether `flags_c` was written.
    pub c_flags_written: bool,
    /// The compiler (`CXX`).
    pub compiler: Option<String>,
    /// The library its objects are linked into, when it names one
    /// (`REAL_LIBRARY`, or `LIBRARY_NAME` without it).
    pub library: Option<String>,
    /// The objects of its library, as written (`LIBRARY_OBJS`).
    pub library_objects: Vec<String>,
    /// Whether what it builds is a shared library.
    pub shared: bool,
    /// Whether what it builds is a program.
    pub program: bool,
    /// The libraries of the tree it links (`STATIC_LIBS`), as written:
    /// `<objects>/<name>.a`, the archive of the target named `name`.
    pub static_libs: Vec<String>,
    /// The shared libraries it links (`SHARED_LIBS`), as written.
    pub shared_libs: Vec<String>,
}
