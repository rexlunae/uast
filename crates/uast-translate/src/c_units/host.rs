use crate::c_units::probe::Probe;
use crate::c_units::units::Trees;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use uast_core::Tree;
use uast_preprocessor::{CFamilyLanguage, Files};

/// Reads files for the preprocessor, relative to the root, and answers its
/// queries as the build's compiler does.
pub(crate) struct Host<'a> {
    pub root: &'a Path,
    pub probe: &'a mut Probe,
    pub trees: &'a mut Trees,
}

impl Files for Host<'_> {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        let Some(relative) = within_root(path) else {
            return Ok(None);
        };
        let candidate = self.root.join(relative);
        let root = uast_mozilla::resolve_existing_prefix(self.root);
        let resolved = uast_mozilla::resolve_existing_prefix(&candidate);
        if !resolved.starts_with(&root) {
            return Ok(None);
        }
        uast_preprocessor::FileSystem.read(&resolved)
    }

    fn query(&mut self, key: &str) -> std::io::Result<Option<i64>> {
        if let Some(&value) = self.probe.answers.get(key) {
            return Ok(Some(value));
        }
        let Some((compiler, flags, language, directory)) = &self.probe.command else {
            return Ok(None);
        };
        let mut child = Command::new(compiler)
            .args(flags)
            .args(["-x", language.as_str(), "-E", "-P", "-"])
            .current_dir(directory)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;
        child.stdin.take().unwrap().write_all(
            format!("#if {key}\n__uast_value__ = {key}\n#else\n__uast_value__ = 0\n#endif\n")
                .as_bytes(),
        )?;
        let output = child.wait_with_output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let value = text
            .lines()
            .find_map(|l| l.trim().strip_prefix("__uast_value__ = "))
            .and_then(|v| {
                v.trim()
                    .trim_end_matches(['L', 'l', 'U', 'u'])
                    .parse::<i64>()
                    .ok()
            });
        let Some(value) = value else {
            return Ok(None);
        };
        self.probe.answers.insert(key.to_string(), value);
        Ok(Some(value))
    }

    fn tree(&mut self, path: &Path, language: CFamilyLanguage) -> Option<(Rc<[u8]>, Rc<Tree>)> {
        self.trees.get(&(path.to_path_buf(), language)).cloned()
    }

    fn keep_tree(
        &mut self,
        path: &Path,
        language: CFamilyLanguage,
        source: Rc<[u8]>,
        tree: Rc<Tree>,
    ) {
        self.trees
            .insert((path.to_path_buf(), language), (source, tree));
    }
}

/// `path` as a relative path inside the root, with no `..` that leaves it;
/// `None` for an absolute path or one that escapes the root.
fn within_root(path: &Path) -> Option<PathBuf> {
    if path.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => normalized.push(part),
            Component::ParentDir => {
                if !normalized.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!normalized.as_os_str().is_empty()).then_some(normalized)
}

/// The files a set of translation units read, relative to the root.
pub(crate) fn read_paths(
    pp: &uast_preprocessor::Preprocessed,
    into: &mut std::collections::BTreeSet<String>,
) {
    for path in pp.paths() {
        if path.is_relative() {
            into.insert(path.to_string_lossy().into_owned());
        }
    }
}

/// The original file, line and column of a 1-based line and column of the
/// preprocessed text.
pub fn original(
    pp: &uast_preprocessor::Preprocessed,
    line: usize,
    column: usize,
) -> Option<(String, usize, usize)> {
    let mut offset = 0;
    for _ in 1..line {
        offset += pp.text[offset..].find('\n')? + 1;
    }
    let (path, line, column) = pp.locate(offset + column.saturating_sub(1))?;
    Some((path.display().to_string(), line, column))
}
