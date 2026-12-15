/// Defines [`CxxLibraryHeader`] from its names.
macro_rules! cxx_library_headers {
    ($($variant:ident => $name:literal,)*) => {
        /// A header of the C++ standard library, by the name
        /// `#include <...>` gives it: every header the standard names
        /// through C++23, the `<c...>` forms of the C headers included.
        /// Where [`Config::cxx_library`](crate::Config::cxx_library) is
        /// [`CxxLibrary::Models`](crate::CxxLibrary::Models), these are
        /// read from uast's models and never from a directory.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum CxxLibraryHeader {
            $(
                #[doc = concat!("`<", $name, ">`.")]
                $variant,
            )*
        }

        impl CxxLibraryHeader {
            /// Every header of the library.
            pub const ALL: &[CxxLibraryHeader] = &[$(Self::$variant,)*];

            /// The name it is included by.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }
        }
    };
}

cxx_library_headers! {
    Algorithm => "algorithm",
    Any => "any",
    Array => "array",
    Atomic => "atomic",
    Barrier => "barrier",
    Bit => "bit",
    Bitset => "bitset",
    Charconv => "charconv",
    Chrono => "chrono",
    Codecvt => "codecvt",
    Compare => "compare",
    Complex => "complex",
    Concepts => "concepts",
    ConditionVariable => "condition_variable",
    Coroutine => "coroutine",
    Deque => "deque",
    Exception => "exception",
    Execution => "execution",
    Expected => "expected",
    Filesystem => "filesystem",
    FlatMap => "flat_map",
    FlatSet => "flat_set",
    Format => "format",
    ForwardList => "forward_list",
    Fstream => "fstream",
    Functional => "functional",
    Future => "future",
    Generator => "generator",
    InitializerList => "initializer_list",
    Iomanip => "iomanip",
    Ios => "ios",
    Iosfwd => "iosfwd",
    Iostream => "iostream",
    Istream => "istream",
    Iterator => "iterator",
    Latch => "latch",
    Limits => "limits",
    List => "list",
    Locale => "locale",
    Map => "map",
    Mdspan => "mdspan",
    Memory => "memory",
    MemoryResource => "memory_resource",
    Mutex => "mutex",
    New => "new",
    Numbers => "numbers",
    Numeric => "numeric",
    Optional => "optional",
    Ostream => "ostream",
    Print => "print",
    Queue => "queue",
    Random => "random",
    Ranges => "ranges",
    Ratio => "ratio",
    Regex => "regex",
    ScopedAllocator => "scoped_allocator",
    Semaphore => "semaphore",
    Set => "set",
    SharedMutex => "shared_mutex",
    SourceLocation => "source_location",
    Span => "span",
    Spanstream => "spanstream",
    Sstream => "sstream",
    Stack => "stack",
    Stacktrace => "stacktrace",
    Stdexcept => "stdexcept",
    Stdfloat => "stdfloat",
    StopToken => "stop_token",
    Streambuf => "streambuf",
    String => "string",
    StringView => "string_view",
    Strstream => "strstream",
    Syncstream => "syncstream",
    SystemError => "system_error",
    Thread => "thread",
    Tuple => "tuple",
    TypeTraits => "type_traits",
    Typeindex => "typeindex",
    Typeinfo => "typeinfo",
    UnorderedMap => "unordered_map",
    UnorderedSet => "unordered_set",
    Utility => "utility",
    Valarray => "valarray",
    Variant => "variant",
    Vector => "vector",
    Version => "version",
    Cassert => "cassert",
    Ccomplex => "ccomplex",
    Cctype => "cctype",
    Cerrno => "cerrno",
    Cfenv => "cfenv",
    Cfloat => "cfloat",
    Cinttypes => "cinttypes",
    Ciso646 => "ciso646",
    Climits => "climits",
    Clocale => "clocale",
    Cmath => "cmath",
    Csetjmp => "csetjmp",
    Csignal => "csignal",
    Cstdalign => "cstdalign",
    Cstdarg => "cstdarg",
    Cstdbool => "cstdbool",
    Cstddef => "cstddef",
    Cstdint => "cstdint",
    Cstdio => "cstdio",
    Cstdlib => "cstdlib",
    Cstring => "cstring",
    Ctgmath => "ctgmath",
    Ctime => "ctime",
    Cuchar => "cuchar",
    Cwchar => "cwchar",
    Cwctype => "cwctype",
}

impl CxxLibraryHeader {
    /// The header `#include <name>` names, if it is one of the library's.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|header| header.name() == name)
    }

    /// uast's model of it, where there is one yet.
    pub fn model(self) -> Option<crate::StandardHeader> {
        crate::StandardHeader::from_name(self.name())
    }
}

impl std::fmt::Display for CxxLibraryHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{}>", self.name())
    }
}
