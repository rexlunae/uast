use crate::paths::{label_dir, resolve_dir};
use std::fmt;

/// A GN label: a target, config or toolchain by directory, name and
/// toolchain (`//base:base(//build/toolchain/linux:clang_x64)`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Label {
    /// The directory, source-absolute and ending with `/` (`//base/`).
    pub dir: String,
    pub name: String,
    /// The toolchain's label, written out (`//build/toolchain/linux:clang_x64`);
    /// empty for a toolchain's own label.
    pub toolchain: String,
}

impl Label {
    /// Reads `input` as a label relative to directory `dir`, in toolchain
    /// `toolchain` unless it names one.
    pub fn parse(input: &str, dir: &str, toolchain: &str) -> Result<Self, String> {
        let (main, toolchain) = match input.find('(') {
            Some(open) => {
                let close = input
                    .strip_suffix(')')
                    .ok_or_else(|| format!("{input:?} is not a label: no \")\" after \"(\""))?;
                let inner = &close[open + 1..];
                let tc = Self::parse(inner, dir, "")?;
                (&input[..open], tc.without_toolchain())
            }
            None => (input, toolchain.to_string()),
        };
        if main.is_empty() {
            return Err("an empty label".into());
        }
        let (path, name) = match main.rfind(':') {
            Some(colon) if !main[..colon].ends_with(':') => {
                (&main[..colon], Some(&main[colon + 1..]))
            }
            _ => (main, None),
        };
        let dir = if path.is_empty() {
            dir.to_string()
        } else {
            resolve_dir(dir, path)
        };
        let name = match name {
            Some(name) if !name.is_empty() => name.to_string(),
            // No name, or nothing after the colon (`//net:`): the target
            // named after its directory, as GN reads it.
            _ => {
                let last = dir.trim_end_matches('/').rsplit('/').next().unwrap_or("");
                if last.is_empty() {
                    return Err(format!("{input:?} is not a label: it names no target"));
                }
                last.to_string()
            }
        };
        Ok(Self {
            dir,
            name,
            toolchain,
        })
    }

    /// `//dir:name`, without the toolchain.
    pub fn without_toolchain(&self) -> String {
        format!("{}:{}", label_dir(&self.dir), self.name)
    }

    /// The label as GN writes it when `default` is the default toolchain:
    /// the toolchain only when it is another one.
    pub fn display_with_default(&self, default: &str) -> String {
        if self.toolchain.is_empty() || self.toolchain == default {
            self.without_toolchain()
        } else {
            format!("{}({})", self.without_toolchain(), self.toolchain)
        }
    }
}

impl fmt::Display for Label {
    /// The label with its toolchain.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.toolchain.is_empty() {
            f.write_str(&self.without_toolchain())
        } else {
            write!(f, "{}({})", self.without_toolchain(), self.toolchain)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_read_relative_to_their_directory() {
        let tc = "//build/toolchain:x";
        let l = Label::parse(":foo", "//a/b/", tc).unwrap();
        assert_eq!(l.to_string(), "//a/b:foo(//build/toolchain:x)");
        let l = Label::parse("//base", "//a/", tc).unwrap();
        assert_eq!(l.without_toolchain(), "//base:base");
        let l = Label::parse("c", "//a/b/", tc).unwrap();
        assert_eq!(l.without_toolchain(), "//a/b/c:c");
        let l = Label::parse("../d:e(//t:y)", "//a/b/", tc).unwrap();
        assert_eq!(l.to_string(), "//a/d:e(//t:y)");
        let l = Label::parse("//:root", "//a/", tc).unwrap();
        assert_eq!(l.without_toolchain(), "//:root");
        assert_eq!(l.display_with_default(tc), "//:root");
    }

    #[test]
    fn a_colon_with_no_name_means_the_directorys_own_target() {
        let tc = "//build/toolchain:x";
        let l = Label::parse("//net:", "//a/", tc).unwrap();
        assert_eq!(l.without_toolchain(), "//net:net");
        let l = Label::parse("../d:", "//a/b/", tc).unwrap();
        assert_eq!(l.without_toolchain(), "//a/d:d");
        assert!(Label::parse("//:", "//a/", tc).is_err());
    }
}
