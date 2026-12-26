use crate::resolve::{display, skipped};
use crate::{TreeOrigin, mozinfo_path, resolve::fragment_checkout_root};
use std::collections::VecDeque;
use std::path::Path;

/// What a configured build's export is made of, relative to the source
/// root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFiles {
    /// `mozinfo.json`, at the top of the object directory: the options, and
    /// the target and host they are for.
    pub mozinfo: String,
    /// The object directory the export describes, relative to the source
    /// root: the one `--build-dir` named (or the only one found), which the
    /// paths below are relative to.
    pub build_dir: String,
    /// The checkout the export was built from, when a fragment says so
    /// (`topsrcdir` or `srcdir`).
    pub tree: Option<TreeOrigin>,
    /// Every `backend.mk`.
    pub backends: Vec<String>,
}

/// The export at the build directory `build_dir` of `root`, if it is there:
/// the options the build wrote, and every `backend.mk` under it.
pub fn exported(root: &Path, build_dir: &str) -> Option<ExportFiles> {
    let mozinfo = mozinfo_path(root, build_dir)?;
    let dir = root.join(build_dir);
    let mut backends = vec![];
    let mut pending = VecDeque::from([dir.clone()]);
    while let Some(here) = pending.pop_front() {
        let Ok(entries) = std::fs::read_dir(&here) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => {
                    if !skipped(&name) {
                        pending.push_back(path);
                    }
                }
                Ok(_) if name == "backend.mk" => {
                    if let Ok(relative) = path.strip_prefix(root) {
                        backends.push(display(relative));
                    }
                }
                _ => {}
            }
        }
    }
    // Sort fragments so discovery and graph construction are deterministic
    // regardless of filesystem directory-entry order.
    backends.sort();
    // Prefer the top-level `objdir/backend.mk` (which names the checkout
    // directly) before inferring a root from nested fragments, checking
    // shallower fragments first.
    let mut tree: Option<TreeOrigin> = None;
    let top_fragment = dir.join("backend.mk");
    if let Ok(text) = std::fs::read_to_string(&top_fragment) {
        tree = fragment_checkout_root(&text, &top_fragment, &dir);
    }
    if tree.is_none() {
        let mut by_depth: Vec<&String> = backends.iter().collect();
        by_depth.sort_by_key(|f| (f.matches('/').count(), f.as_str()));
        for file in by_depth {
            let fragment_path = root.join(file);
            let Ok(text) = std::fs::read_to_string(&fragment_path) else {
                continue;
            };
            if let Some(origin) = fragment_checkout_root(&text, &fragment_path, &dir) {
                tree = Some(origin);
                break;
            }
        }
    }
    Some(ExportFiles {
        mozinfo,
        build_dir: build_dir.trim_end_matches('/').to_string(),
        tree,
        backends,
    })
}
