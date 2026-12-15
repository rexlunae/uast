/// A header of the C or C++ standard library that uast models with its
/// own declarations: the standard's types, macros and functions, for the
/// LP64 data model the translation targets. An `#include` of one that no
/// searched directory holds reads the model in its place when
/// [`Config::standard_headers`](crate::Config::standard_headers) is set,
/// so a unit sees `size_t`, `int32_t` or `printf` declared without any
/// system header being read. Each function stays the system's, called by
/// its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StandardHeader {
    /// `<assert.h>`.
    CAssert,
    /// `<ctype.h>`.
    CCtype,
    /// `<inttypes.h>`.
    CInttypes,
    /// `<limits.h>`.
    CLimits,
    /// `<math.h>`.
    CMath,
    /// `<stdbool.h>`.
    CStdbool,
    /// `<stddef.h>`.
    CStddef,
    /// `<stdint.h>`.
    CStdint,
    /// `<stdio.h>`.
    CStdio,
    /// `<stdlib.h>`.
    CStdlib,
    /// `<string.h>`.
    CString,
    /// `<wchar.h>`.
    CWchar,
    /// `<cassert>`.
    CxxAssert,
    /// `<cctype>`.
    CxxCtype,
    /// `<cinttypes>`.
    CxxInttypes,
    /// `<climits>`.
    CxxLimits,
    /// `<cmath>`.
    CxxMath,
    /// `<cstddef>`.
    CxxStddef,
    /// `<cstdint>`.
    CxxStdint,
    /// `<cstdio>`.
    CxxStdio,
    /// `<cstdlib>`.
    CxxStdlib,
    /// `<cstring>`.
    CxxString,
    /// uast's own: the streams every stream header reads (`<__uast_streams>`).
    CxxStreams,
    /// `<ios>`.
    CxxIos,
    /// `<iosfwd>`.
    CxxIosfwd,
    /// `<streambuf>`.
    CxxStreambuf,
    /// `<istream>`.
    CxxIstream,
    /// `<ostream>`.
    CxxOstream,
    /// `<iostream>`.
    CxxIostream,
    /// `<sstream>`.
    CxxSstream,
    /// `<fstream>`.
    CxxFstream,
    /// `<initializer_list>`.
    CxxInitializerList,
    /// `<string>`.
    CxxText,
    /// `<regex>`.
    CxxRegex,
    /// `<vector>`.
    CxxVector,
}

impl StandardHeader {
    /// Every modelled header.
    pub const ALL: [StandardHeader; 35] = [
        Self::CAssert,
        Self::CCtype,
        Self::CInttypes,
        Self::CLimits,
        Self::CMath,
        Self::CStdbool,
        Self::CStddef,
        Self::CStdint,
        Self::CStdio,
        Self::CStdlib,
        Self::CString,
        Self::CWchar,
        Self::CxxAssert,
        Self::CxxCtype,
        Self::CxxInttypes,
        Self::CxxLimits,
        Self::CxxMath,
        Self::CxxStddef,
        Self::CxxStdint,
        Self::CxxStdio,
        Self::CxxStdlib,
        Self::CxxString,
        Self::CxxStreams,
        Self::CxxIos,
        Self::CxxIosfwd,
        Self::CxxStreambuf,
        Self::CxxIstream,
        Self::CxxOstream,
        Self::CxxIostream,
        Self::CxxSstream,
        Self::CxxFstream,
        Self::CxxInitializerList,
        Self::CxxText,
        Self::CxxRegex,
        Self::CxxVector,
    ];

    /// The header `#include <name>` names, if it is modelled.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|header| header.name() == name)
    }

    /// The name it is included by.
    pub fn name(self) -> &'static str {
        match self {
            Self::CAssert => "assert.h",
            Self::CCtype => "ctype.h",
            Self::CInttypes => "inttypes.h",
            Self::CLimits => "limits.h",
            Self::CMath => "math.h",
            Self::CStdbool => "stdbool.h",
            Self::CStddef => "stddef.h",
            Self::CStdint => "stdint.h",
            Self::CStdio => "stdio.h",
            Self::CStdlib => "stdlib.h",
            Self::CString => "string.h",
            Self::CWchar => "wchar.h",
            Self::CxxAssert => "cassert",
            Self::CxxCtype => "cctype",
            Self::CxxInttypes => "cinttypes",
            Self::CxxLimits => "climits",
            Self::CxxMath => "cmath",
            Self::CxxStddef => "cstddef",
            Self::CxxStdint => "cstdint",
            Self::CxxStdio => "cstdio",
            Self::CxxStdlib => "cstdlib",
            Self::CxxString => "cstring",
            Self::CxxStreams => "__uast_streams",
            Self::CxxIos => "ios",
            Self::CxxIosfwd => "iosfwd",
            Self::CxxStreambuf => "streambuf",
            Self::CxxIstream => "istream",
            Self::CxxOstream => "ostream",
            Self::CxxIostream => "iostream",
            Self::CxxSstream => "sstream",
            Self::CxxFstream => "fstream",
            Self::CxxText => "string",
            Self::CxxRegex => "regex",
            Self::CxxInitializerList => "initializer_list",
            Self::CxxVector => "vector",
        }
    }

    /// The model's text.
    pub fn text(self) -> &'static str {
        match self {
            Self::CAssert => include_str!("standard/assert.h"),
            Self::CCtype => include_str!("standard/ctype.h"),
            Self::CInttypes => include_str!("standard/inttypes.h"),
            Self::CLimits => include_str!("standard/limits.h"),
            Self::CMath => include_str!("standard/math.h"),
            Self::CStdbool => include_str!("standard/stdbool.h"),
            Self::CStddef => include_str!("standard/stddef.h"),
            Self::CStdint => include_str!("standard/stdint.h"),
            Self::CStdio => include_str!("standard/stdio.h"),
            Self::CStdlib => include_str!("standard/stdlib.h"),
            Self::CString => include_str!("standard/string.h"),
            Self::CWchar => include_str!("standard/wchar.h"),
            Self::CxxAssert => include_str!("standard/cassert"),
            Self::CxxCtype => include_str!("standard/cctype"),
            Self::CxxInttypes => include_str!("standard/cinttypes"),
            Self::CxxLimits => include_str!("standard/climits"),
            Self::CxxMath => include_str!("standard/cmath"),
            Self::CxxStddef => include_str!("standard/cstddef"),
            Self::CxxStdint => include_str!("standard/cstdint"),
            Self::CxxStdio => include_str!("standard/cstdio"),
            Self::CxxStdlib => include_str!("standard/cstdlib"),
            Self::CxxString => include_str!("standard/cstring"),
            Self::CxxStreams => include_str!("standard/__uast_streams"),
            Self::CxxIos => include_str!("standard/ios"),
            Self::CxxIosfwd => include_str!("standard/iosfwd"),
            Self::CxxStreambuf => include_str!("standard/streambuf"),
            Self::CxxIstream => include_str!("standard/istream"),
            Self::CxxOstream => include_str!("standard/ostream"),
            Self::CxxIostream => include_str!("standard/iostream"),
            Self::CxxSstream => include_str!("standard/sstream"),
            Self::CxxFstream => include_str!("standard/fstream"),
            Self::CxxText => include_str!("standard/string"),
            Self::CxxRegex => include_str!("standard/regex"),
            Self::CxxInitializerList => include_str!("standard/initializer_list"),
            Self::CxxVector => include_str!("standard/vector"),
        }
    }

    /// The path the model is read as: absolute, so that it is never taken
    /// for a file of the translated tree, and under no real directory.
    pub fn path(self) -> std::path::PathBuf {
        std::path::Path::new(MODELS).join(self.name())
    }

    /// Whether `path` is where a model is read as.
    pub fn is_model_path(path: &std::path::Path) -> bool {
        path.parent() == Some(std::path::Path::new(MODELS))
    }
}

/// The directory, under no real one, that the models are read as being in.
const MODELS: &str = "/<uast standard library>";
