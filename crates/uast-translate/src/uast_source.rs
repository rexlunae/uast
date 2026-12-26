use std::fmt;
use std::path::PathBuf;

/// Where a generated crate gets the `uast` crates it depends on at run time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UastSource {
    /// A published version.
    Version(String),
    /// A git repository at a revision.
    Git { url: String, rev: String },
    /// A local checkout.
    Path(PathBuf),
}

impl Default for UastSource {
    fn default() -> Self {
        Self::Version(env!("CARGO_PKG_VERSION").to_string())
    }
}

impl UastSource {
    /// The dependency's source, as a `Cargo.toml` inline table writes it.
    pub fn dependency_spec(&self) -> String {
        match self {
            Self::Version(version) => format!("version = {version:?}"),
            Self::Git { url, rev } => format!("git = {url:?}, rev = {rev:?}"),
            Self::Path(path) => format!("path = {:?}", path.display().to_string()),
        }
    }
}

impl fmt::Display for UastSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version(version) => f.write_str(version),
            Self::Git { url, rev } => write!(f, "git+{url}#{rev}"),
            Self::Path(path) => write!(f, "{}", path.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::UastSource;
    use std::path::PathBuf;

    #[test]
    fn each_source_displays_and_writes_its_dependency_spec() {
        let version = UastSource::Version("0.1.5".into());
        assert_eq!(version.to_string(), "0.1.5");
        assert_eq!(version.dependency_spec(), "version = \"0.1.5\"");

        let git = UastSource::Git {
            url: "https://example.invalid/uast".into(),
            rev: "abc123".into(),
        };
        assert_eq!(git.to_string(), "git+https://example.invalid/uast#abc123");
        assert_eq!(
            git.dependency_spec(),
            "git = \"https://example.invalid/uast\", rev = \"abc123\""
        );

        let path = UastSource::Path(PathBuf::from("/opt/uast"));
        assert_eq!(path.to_string(), "/opt/uast");
        assert_eq!(path.dependency_spec(), "path = \"/opt/uast\"");
    }
}
