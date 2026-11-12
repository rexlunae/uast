//! What `rustc` answers about itself and its targets, for a build that
//! asks the compiler questions (`rustc -vV`, `rustc --print=cfg`) rather
//! than compiling with it.

use crate::library::Ran;

mod commit;
pub use commit::Commit;

/// Each target's `cfg` settings, as rustc prints them.
const TARGETS: &str = include_str!("targets.txt");

/// The compiler being stood in for: what `rustc -vV` reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rustc {
    /// The release, such as `1.99.1` or `1.93.0-dev`.
    pub release: String,
    /// The commit it was built from, in full or abbreviated, when known.
    pub commit: Option<Commit>,
    /// The date of that commit (`2026-10-13`), when known.
    pub commit_date: Option<String>,
    /// The target it runs on.
    pub host: String,
    /// The LLVM it is built with, when known.
    pub llvm_version: Option<String>,
}

impl Rustc {
    /// A compiler of `release` running on `host`, nothing else known.
    pub fn new(release: impl Into<String>, host: impl Into<String>) -> Self {
        Self {
            release: release.into(),
            commit: None,
            commit_date: None,
            host: host.into(),
            llvm_version: None,
        }
    }

    /// The compiler a `rustc --version` line names (`rustc 1.93.0-dev
    /// (a1b2c3d4e 2026-01-02)`, or the bare release), on `host`.
    pub fn from_version_line(line: &str, host: impl Into<String>) -> Option<Self> {
        let rest = line.trim().strip_prefix("rustc ").unwrap_or(line.trim());
        let (release, extra) = match rest.split_once(' ') {
            Some((r, e)) => (r, Some(e)),
            None => (rest, None),
        };
        if release.is_empty() || !release.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let mut rustc = Self::new(release, host);
        if let Some(inside) = extra
            .and_then(|e| e.trim().strip_prefix('('))
            .and_then(|e| e.strip_suffix(')'))
        {
            let mut words = inside.split_whitespace();
            // The line shows the commit abbreviated; a full hash is never
            // made up from it.
            rustc.commit = words.next().map(|w| Commit::Abbreviated(w.to_string()));
            rustc.commit_date = words.next().map(str::to_string);
        }
        Some(rustc)
    }

    /// The first line of `rustc --version`.
    pub fn version_line(&self) -> String {
        match (self.commit.as_ref().map(Commit::short), &self.commit_date) {
            (Some(short), Some(date)) => {
                format!("rustc {} ({short} {date})", self.release)
            }
            _ => format!("rustc {}", self.release),
        }
    }

    /// What `rustc -vV` prints.
    pub fn verbose_version(&self) -> String {
        let unknown = "unknown".to_string();
        let mut out = format!(
            "{}\nbinary: rustc\ncommit-hash: {}\ncommit-date: {}\nhost: {}\nrelease: {}\n",
            self.version_line(),
            self.commit
                .as_ref()
                .and_then(Commit::full)
                .unwrap_or(&unknown),
            self.commit_date.as_ref().unwrap_or(&unknown),
            self.host,
            self.release
        );
        if let Some(llvm) = &self.llvm_version {
            out.push_str(&format!("LLVM version: {llvm}\n"));
        }
        out
    }

    /// What rustc run with `args` (its own name not among them) prints,
    /// for the questions it answers without compiling: its version, and
    /// `--print cfg` for a known target. `None` for anything else, which
    /// is compiling or a question not known here.
    pub fn answer(&self, args: &[String]) -> Option<Ran> {
        let mut verbose = false;
        let mut version = false;
        let mut prints = vec![];
        let mut target = None;
        let mut i = 0;
        while i < args.len() {
            let a = args[i].as_str();
            let mut value = |name: &str| -> Option<Option<String>> {
                if a == name {
                    i += 1;
                    Some(args.get(i).cloned())
                } else {
                    a.strip_prefix(name)
                        .and_then(|r| r.strip_prefix('='))
                        .map(|v| Some(v.to_string()))
                }
            };
            if let Some(v) = value("--print") {
                prints.push(v?);
            } else if let Some(v) = value("--target") {
                target = Some(v?);
            } else {
                match a {
                    "-v" | "--verbose" => verbose = true,
                    "-V" | "--version" => version = true,
                    "-vV" | "-Vv" => {
                        verbose = true;
                        version = true;
                    }
                    _ => return None,
                }
            }
            i += 1;
        }
        let mut out = String::new();
        if version {
            if verbose {
                out.push_str(&self.verbose_version());
            } else {
                out.push_str(&self.version_line());
                out.push('\n');
            }
        }
        for print in &prints {
            match print.as_str() {
                "cfg" => {
                    let triple = target.as_deref().unwrap_or(&self.host);
                    for line in target_cfg_lines(triple)? {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
                _ => return None,
            }
        }
        if !version && prints.is_empty() {
            return None;
        }
        Some(Ran {
            status: Some(0),
            stdout: out.into_bytes(),
            stderr: vec![],
        })
    }
}

/// The lines `rustc --print cfg --target <triple>` prints, for a target
/// known here.
fn target_cfg_lines(triple: &str) -> Option<Vec<&'static str>> {
    let mut lines = None;
    for line in TARGETS.lines() {
        if let Some(name) = line.strip_prefix("== ") {
            if lines.is_some() {
                break;
            }
            if name == triple {
                lines = Some(vec![]);
            }
        } else if let Some(found) = &mut lines
            && !line.starts_with('#')
            && !line.is_empty()
        {
            found.push(line);
        }
    }
    lines
}

/// The `cfg` settings a known target has, as a build script's
/// `CARGO_CFG_*` variables and `#[cfg]` read them: `unix`, `target_os =
/// "linux"`...
pub fn target_cfg(triple: &str) -> Option<Vec<(String, Option<String>)>> {
    Some(
        target_cfg_lines(triple)?
            .into_iter()
            .map(|line| match line.split_once('=') {
                Some((k, v)) => (k.to_string(), Some(v.trim_matches('"').to_string())),
                None => (line.to_string(), None),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn version_and_cfg() {
        let rustc = Rustc::from_version_line(
            "rustc 1.93.0-dev (a1b2c3d4e 2026-01-02)",
            "x86_64-unknown-linux-gnu",
        )
        .unwrap();
        let out = rustc.answer(&args(&["-vV"])).unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.starts_with("rustc 1.93.0-dev (a1b2c3d4e 2026-01-02)\n"));
        // Only the abbreviation is known, so no full hash is claimed.
        assert!(text.contains("\ncommit-hash: unknown\n"), "{text}");
        assert!(text.contains("\nhost: x86_64-unknown-linux-gnu\n"));
        assert!(text.contains("\nrelease: 1.93.0-dev\n"));
        let cfg = rustc
            .answer(&args(&["--print=cfg", "--target=aarch64-linux-android"]))
            .unwrap();
        let cfg = String::from_utf8(cfg.stdout).unwrap();
        assert!(cfg.contains("target_os=\"android\"\n"), "{cfg}");
        assert!(cfg.contains("\nunix\n"), "{cfg}");
        assert!(
            rustc
                .answer(&args(&["--print", "cfg", "--target", "nope"]))
                .is_none()
        );
        assert!(rustc.answer(&args(&["lib.rs"])).is_none());
        // A full hash is shown whole by -vV and abbreviated by --version.
        let mut full = rustc.clone();
        full.commit = Some(Commit::Full(
            "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678".into(),
        ));
        let text = String::from_utf8(full.answer(&args(&["-vV"])).unwrap().stdout).unwrap();
        assert!(
            text.starts_with("rustc 1.93.0-dev (a1b2c3d4e 2026-01-02)\n"),
            "{text}"
        );
        assert!(text.contains("\ncommit-hash: a1b2c3d4e5f60718293a4b5c6d7e8f9012345678\n"));
        let windows = target_cfg("x86_64-pc-windows-msvc").unwrap();
        assert!(windows.contains(&("windows".to_string(), None)));
        assert!(windows.contains(&("target_env".to_string(), Some("msvc".to_string()))));
    }
}
