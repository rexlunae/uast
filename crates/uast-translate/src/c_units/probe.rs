use crate::c_units::command::normalize;
use crate::c_units::probe_output::ProbeOutput;
use anyhow::{Context, Result, bail, ensure};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What the toolchain's compiler says about itself under a target's flags.
#[derive(Debug, Default)]
pub(crate) struct Probe {
    pub defines: Vec<String>,
    pub quote_dirs: Vec<PathBuf>,
    pub system_dirs: Vec<PathBuf>,
    /// The headers the target forces into every unit (`-include`), in the
    /// order the compiler reads them.
    pub forced: Vec<String>,
    /// Which of them the compiler could not find, and so were never part of
    /// the macros above: the tree has to read them itself.
    pub unfound: Vec<String>,
    pub answers: HashMap<String, i64>,
    pub command: Option<(PathBuf, Vec<String>, String, PathBuf)>,
}

/// Whether the tool may run `compiler` to ask it what it predefines.
///
/// A compiler the tree supplies is a program the project would be running:
/// a checkout that ships a binary and names it `CXX` in a `backend.mk` gets
/// it run with the privileges of the person translating. So it is refused
/// unless it is a path outside the tree the build names. Both paths are
/// resolved through symlinks first, so a link inside the tree cannot hide a
/// program the tree supplies, and a path through a link to the tree cannot
/// hide the tree.
pub(crate) fn probe_may_run(compiler: &Path, tree: &Path) -> Result<()> {
    let compiler = uast_mozilla::resolve_existing_prefix(compiler);
    let tree = uast_mozilla::resolve_existing_prefix(tree);
    if compiler.starts_with(&tree) {
        bail!(
            "{} is inside the tree being translated; a build may name a compiler, but this \
             tool does not run a program the project supplies",
            compiler.display()
        );
    }
    Ok(())
}

/// Asks `compiler` for its predefined macros and search directories.
pub(crate) fn probe_command(
    compiler: &Path,
    flags: &[String],
    language: &str,
    directory: &Path,
) -> Result<ProbeOutput> {
    check_probe_flags(flags)?;
    let run = |flags: &[String]| -> Result<std::process::Output> {
        Command::new(compiler)
            .args(flags)
            .args(["-x", language, "-dM", "-E", "-v", "-"])
            .current_dir(directory)
            .stdin(std::process::Stdio::null())
            .output()
            .with_context(|| format!("run the build's compiler {}", compiler.display()))
    };
    let mut current = flags.to_vec();
    let mut dropped: Vec<String> = vec![];
    loop {
        let output = run(&current)?;
        if output.status.success() {
            return Ok(ProbeOutput {
                output,
                flags: current,
                dropped,
            });
        }
        let Ok(header) = missing_include(&output) else {
            return Err(anyhow::anyhow!(
                "the build's compiler {} failed to report its settings:\n{}",
                compiler.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        };
        let shorter = without_forced(&current, |forced| forced == header);
        if shorter.len() == current.len() {
            return Err(anyhow::anyhow!(
                "the build's compiler {} failed to report its settings, and {header} is not one \
                 it is told to force in:\n{}",
                compiler.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        dropped.push(header);
        current = shorter;
    }
}

/// Refuses a flag with which the build would make the compiler load a plugin,
/// a loader or its own tools: those run code the checkout supplies, and the
/// probe runs the toolchain's compiler with the build's flags.
fn check_probe_flags(flags: &[String]) -> Result<()> {
    for flag in flags {
        let rejected = flag.starts_with("-fplugin")
            || flag.starts_with("-fpass-plugin")
            || flag.starts_with("-iplugindir")
            || flag == "-B"
            || flag.starts_with("-B")
            || flag.starts_with("-load")
            || flag == "-plugin"
            || flag.starts_with("-plugin-arg")
            || flag == "-add-plugin"
            || flag == "-specs"
            || flag.starts_with("-specs=")
            || flag == "--specs"
            || flag.starts_with("--specs=")
            || flag == "-wrapper";
        if rejected {
            bail!(
                "the build's compiler flags contain `{flag}`, which loads or runs toolchain code \
                 or a plugin; the probe refuses it"
            );
        }
    }
    Ok(())
}

/// `flags` without the forced includes `drop` says to take off: the
/// `-include` option and its value, wherever they stand, and the joined form.
fn without_forced(flags: &[String], drop: impl Fn(&str) -> bool) -> Vec<String> {
    let mut kept = Vec::with_capacity(flags.len());
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        if flag == "-include" || flag == "--include" {
            let value = rest.next();
            match value {
                Some(value) if !drop(value) => {
                    kept.push(flag.clone());
                    kept.push(value.clone());
                }
                Some(_) => {}
                None => kept.push(flag.clone()),
            }
            continue;
        }
        let joined = flag
            .strip_prefix("-include")
            .or_else(|| flag.strip_prefix("--include"));
        match joined {
            Some(header) if !header.starts_with('-') && !header.is_empty() => {
                if !drop(header) {
                    kept.push(flag.clone());
                }
            }
            _ => kept.push(flag.clone()),
        }
    }
    kept
}

/// The name of the header a failed run could not find, as clang says it
/// (`fatal error: 'name' file not found`) or as GCC does (`fatal error:
/// name: No such file or directory`).
fn missing_include(output: &std::process::Output) -> Result<String> {
    let text = String::from_utf8_lossy(&output.stderr);
    let after = text
        .rfind("fatal error:")
        .map(|at| &text[at + "fatal error:".len()..])
        .with_context(|| {
            format!(
                "the build's compiler failed, and said nothing of a missing file:\n{}",
                text.trim()
            )
        })?;
    let message = after.lines().next().unwrap_or_default().trim();
    if let Some(open) = message.find('\'')
        && let Some(close) = message[open + 1..].find('\'')
    {
        return Ok(message[open + 1..open + 1 + close].to_string());
    }
    let name = message
        .split_once(':')
        .map(|(name, _)| name)
        .unwrap_or(message)
        .trim();
    ensure!(
        !name.is_empty(),
        "the build's compiler could not find a file, and did not name it"
    );
    Ok(name.to_string())
}

/// Resolves `dir` as the compiler printed it, relative to the build
/// directory, to a path from the root when it is inside the tree.
pub(crate) fn build_path(build_dir: &Path, root: &Path, path: &str) -> PathBuf {
    let absolute = normalize(&build_dir.join(path));
    match absolute.strip_prefix(root) {
        Ok(relative) => relative.to_path_buf(),
        Err(_) => absolute,
    }
}
