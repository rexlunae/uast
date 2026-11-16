/// One of the three finders CPython's `sys.meta_path` starts with, in
/// their order there. Each stands for the part of the host's own search
/// for a module that CPython's finder of that name does, so that a
/// finder a program puts between two of them is asked exactly where
/// CPython asks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StandardFinder {
    /// `BuiltinImporter`: the modules compiled into CPython.
    Builtin,
    /// `FrozenImporter`: the modules CPython carries frozen.
    Frozen,
    /// `PathFinder`: everything found by a search path, which is the rest
    /// of the standard library and the program's own files.
    Path,
}

impl StandardFinder {
    /// The three, in the order `sys.meta_path` starts with them.
    pub(crate) const ALL: [StandardFinder; 3] = [
        StandardFinder::Builtin,
        StandardFinder::Frozen,
        StandardFinder::Path,
    ];

    /// The name of CPython's class.
    pub(crate) fn class_name(self) -> &'static str {
        match self {
            StandardFinder::Builtin => "BuiltinImporter",
            StandardFinder::Frozen => "FrozenImporter",
            StandardFinder::Path => "PathFinder",
        }
    }

    /// The finder that has the module `name` in CPython 3.13: by its
    /// `sys.builtin_module_names` and its frozen modules, with every
    /// other name the path finder's. Where the module comes from here
    /// (native, frozen with the interpreter, a file) does not matter: this
    /// is only the place in the order at which the host looks.
    pub(crate) fn of(name: &str) -> StandardFinder {
        if BUILTIN.binary_search(&name).is_ok() {
            StandardFinder::Builtin
        } else if FROZEN.binary_search(&name).is_ok() {
            StandardFinder::Frozen
        } else {
            StandardFinder::Path
        }
    }
}

/// CPython 3.13's `sys.builtin_module_names` on Linux, sorted.
const BUILTIN: &[&str] = &[
    "_abc",
    "_ast",
    "_asyncio",
    "_bisect",
    "_blake2",
    "_bz2",
    "_codecs",
    "_codecs_cn",
    "_codecs_hk",
    "_codecs_iso2022",
    "_codecs_jp",
    "_codecs_kr",
    "_codecs_tw",
    "_collections",
    "_contextvars",
    "_csv",
    "_ctypes",
    "_curses",
    "_curses_panel",
    "_datetime",
    "_decimal",
    "_elementtree",
    "_functools",
    "_hashlib",
    "_heapq",
    "_imp",
    "_interpchannels",
    "_interpqueues",
    "_interpreters",
    "_io",
    "_json",
    "_locale",
    "_lsprof",
    "_lzma",
    "_md5",
    "_multibytecodec",
    "_multiprocessing",
    "_opcode",
    "_operator",
    "_pickle",
    "_posixshmem",
    "_posixsubprocess",
    "_queue",
    "_random",
    "_sha1",
    "_sha2",
    "_sha3",
    "_signal",
    "_socket",
    "_sqlite3",
    "_sre",
    "_ssl",
    "_stat",
    "_statistics",
    "_string",
    "_struct",
    "_suggestions",
    "_symtable",
    "_sysconfig",
    "_thread",
    "_tokenize",
    "_tracemalloc",
    "_typing",
    "_uuid",
    "_warnings",
    "_weakref",
    "_zoneinfo",
    "array",
    "atexit",
    "binascii",
    "builtins",
    "cmath",
    "errno",
    "faulthandler",
    "fcntl",
    "gc",
    "grp",
    "itertools",
    "marshal",
    "math",
    "mmap",
    "posix",
    "pwd",
    "pyexpat",
    "readline",
    "resource",
    "select",
    "sys",
    "syslog",
    "termios",
    "time",
    "unicodedata",
    "zlib",
];

/// CPython 3.13's frozen modules (without its test modules), sorted.
const FROZEN: &[&str] = &[
    "_collections_abc",
    "_frozen_importlib",
    "_frozen_importlib_external",
    "_sitebuiltins",
    "abc",
    "codecs",
    "genericpath",
    "importlib.machinery",
    "importlib.util",
    "io",
    "ntpath",
    "os",
    "os.path",
    "posixpath",
    "runpy",
    "site",
    "stat",
    "zipimport",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_sorted_for_the_search() {
        assert!(BUILTIN.is_sorted());
        assert!(FROZEN.is_sorted());
    }

    #[test]
    fn a_module_is_its_cpython_finders() {
        assert_eq!(StandardFinder::of("sys"), StandardFinder::Builtin);
        assert_eq!(StandardFinder::of("os.path"), StandardFinder::Frozen);
        assert_eq!(StandardFinder::of("json"), StandardFinder::Path);
        assert_eq!(StandardFinder::of("widget"), StandardFinder::Path);
    }
}
