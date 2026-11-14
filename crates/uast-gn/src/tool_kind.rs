/// A tool a GN toolchain defines with `tool("name")`: what it is used for,
/// which for the compilers is the kind of source it compiles.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum ToolKind {
    /// `cc`: C.
    Cc,
    /// `cxx`: C++.
    Cxx,
    /// `cxx_module`: C++ module interfaces.
    CxxModule,
    /// `objc`: Objective-C.
    Objc,
    /// `objcxx`: Objective-C++.
    Objcxx,
    /// `asm`: assembly.
    Asm,
    /// `rc`: Windows resource scripts.
    Rc,
    /// `swift`: Swift.
    Swift,
    /// Any other tool (linkers, `stamp`, `copy`, `action`, the Rust tools),
    /// by the name GN gives it; none of them compiles a listed source.
    Other(String),
}

impl ToolKind {
    /// The tool `name` names.
    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            "cc" => Self::Cc,
            "cxx" => Self::Cxx,
            "cxx_module" => Self::CxxModule,
            "objc" => Self::Objc,
            "objcxx" => Self::Objcxx,
            "asm" => Self::Asm,
            "rc" => Self::Rc,
            "swift" => Self::Swift,
            other => Self::Other(other.to_string()),
        }
    }

    /// The tool GN compiles the source `path` with, by its extension, for
    /// the kinds of source a C-family target compiles; `None` for a header,
    /// an object file and anything else that is not compiled on its own.
    pub(crate) fn for_source(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let (_, extension) = name.rsplit_once('.')?;
        Some(match extension {
            "c" => Self::Cc,
            "cc" | "cpp" | "cxx" | "c++" => Self::Cxx,
            "m" => Self::Objc,
            "mm" => Self::Objcxx,
            "s" | "S" | "asm" => Self::Asm,
            "rc" => Self::Rc,
            _ => return None,
        })
    }
}
