use std::fmt;

use super::CxxVersion;

/// The language standard of a `-std=` flag: `c++17`, `gnu++20` and so on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Standard {
    /// Whether it is the GNU dialect (`gnu++`, which also defines `linux`
    /// and `unix`) rather than the ISO one.
    pub gnu: bool,
    pub version: CxxVersion,
}

impl Standard {
    /// The standard a `-std=` value names: `c++17`, `gnu++1z`, `c++2b`.
    /// A value this does not know is kept in [`CxxVersion::Other`].
    pub fn from_name(name: &str) -> Standard {
        let gnu = name.starts_with("gnu");
        let rest = name.trim_start_matches("gnu++").trim_start_matches("c++");
        Standard {
            gnu,
            version: CxxVersion::from_name(rest),
        }
    }
}

impl Default for Standard {
    fn default() -> Standard {
        Standard {
            gnu: true,
            version: CxxVersion::Cxx17,
        }
    }
}

impl fmt::Display for Standard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dialect = if self.gnu { "gnu++" } else { "c++" };
        write!(f, "{dialect}{}", self.version.as_str())
    }
}
