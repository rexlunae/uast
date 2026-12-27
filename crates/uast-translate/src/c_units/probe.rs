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
    let mut current = validated_probe_flags(flags)?;
    let run = |flags: &[String]| -> Result<std::process::Output> {
        Command::new(compiler)
            .args(flags)
            .args(["-x", language, "-dM", "-E", "-v", "-"])
            .current_dir(directory)
            .stdin(std::process::Stdio::null())
            .output()
            .with_context(|| format!("run the build's compiler {}", compiler.display()))
    };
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

/// The build's compiler flags that may go to the probe: a response file or
/// a flag that can load or run code is refused, options that affect
/// preprocessing, the target or the language are kept, and every other
/// option is left out rather than passed to the compiler.
fn validated_probe_flags(flags: &[String]) -> Result<Vec<String>> {
    for (index, flag) in flags.iter().enumerate() {
        if flag.starts_with('@') {
            bail!(
                "the build's compiler flags contain `{flag}`, a response file; the probe does not \
                 expand response files"
            );
        }
        if let Some(what) = runs_code(flag) {
            if (flag == "-Xclang" || flag.starts_with("-Xclang="))
                && let Some(following) = flags.get(index + 1)
                && !following.is_empty()
            {
                bail!(
                    "the build's compiler flags pass `-Xclang {following}`, which {what}; the \
                     probe refuses it"
                );
            }
            bail!(
                "the build's compiler flags contain `{flag}`, which {what}; the probe refuses it"
            );
        }
    }
    let mut kept = Vec::with_capacity(flags.len());
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        if takes_separate_value(flag) {
            kept.push(flag.clone());
            if let Some(value) = rest.next() {
                kept.push(value.clone());
            }
            continue;
        }
        if allowed_joined(flag) {
            kept.push(flag.clone());
        }
    }
    Ok(kept)
}

/// What `flag` does that lets the build load or run code, when it does.
fn runs_code(flag: &str) -> Option<&'static str> {
    if flag == "-Xclang" || flag.starts_with("-Xclang=") {
        return Some("passes options straight to the compiler's front end");
    }
    if flag == "-B" || flag.starts_with("-B") {
        return Some("makes the compiler search for its own tools there");
    }
    if flag.starts_with("-fplugin")
        || flag.starts_with("-fpass-plugin")
        || flag.starts_with("-iplugindir")
    {
        return Some("loads a compiler plugin or searches for one");
    }
    if flag == "-load" || flag.starts_with("-load=") {
        return Some("loads a compiler plugin");
    }
    if flag == "-plugin" || flag.starts_with("-plugin-arg") || flag == "-add-plugin" {
        return Some("loads a compiler plugin");
    }
    if flag == "-specs"
        || flag.starts_with("-specs=")
        || flag == "--specs"
        || flag.starts_with("--specs=")
    {
        return Some("reads a specs file that can add any option");
    }
    if flag == "-wrapper"
        || flag.starts_with("-wrapper=")
        || flag == "--config"
        || flag.starts_with("--config=")
    {
        return Some("runs a wrapper or reads a compiler configuration file");
    }
    if flag == "-cc1" || flag == "-cc1as" {
        return Some("runs the compiler's internal front end directly");
    }
    None
}

/// Options whose value is the next argument.
fn takes_separate_value(flag: &str) -> bool {
    matches!(
        flag,
        "-D" | "-U"
            | "-I"
            | "-isystem"
            | "-iquote"
            | "-idirafter"
            | "-iprefix"
            | "-iwithprefix"
            | "-iwithprefixbefore"
            | "-include"
            | "--include"
            | "-imacros"
            | "-include-pch"
            | "-isysroot"
            | "-F"
            | "-iframework"
            | "-cxx-isystem"
            | "-c-isystem"
            | "-stdlib++-isystem"
            | "-internal-isystem"
            | "-internal-externc-isystem"
            | "--sysroot"
            | "-target"
            | "-arch"
            | "-x"
    )
}

/// Whether `flag` is an option in the probe's allowlist that affects
/// preprocessing, the target or the language.
fn allowed_joined(flag: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "-D",
        "-U",
        "-I",
        "-std=",
        "-stdlib=",
        "-isystem",
        "-iquote",
        "-idirafter",
        "-iprefix",
        "-iwithprefix",
        "-include",
        "--include",
        "-imacros",
        "-include-pch",
        "-isysroot",
        "-F",
        "-iframework",
        "-cxx-isystem",
        "-c-isystem",
        "-stdlib++-isystem",
        "-internal-isystem",
        "-internal-externc-isystem",
        "--sysroot=",
        "--target=",
        "-O",
        "-m",
    ];
    if flag == "-mllvm" || flag.starts_with("-mllvm=") {
        return false;
    }
    if PREFIXES.iter().any(|prefix| flag.starts_with(prefix)) {
        return true;
    }
    matches!(
        flag,
        "-ansi"
            | "-pedantic"
            | "-pedantic-errors"
            | "-undef"
            | "-nostdinc"
            | "-nostdinc++"
            | "-nostdlibinc"
            | "-pthread"
    ) || preprocess_f_flag(flag)
}

/// The `-f` options that change predefined macros or language rules the
/// preprocessor sees: plugins and similar options are refused elsewhere.
fn preprocess_f_flag(flag: &str) -> bool {
    const EXACT: &[&str] = &[
        "-fPIC",
        "-fpic",
        "-fPIE",
        "-fpie",
        "-fno-PIC",
        "-fno-pic",
        "-fno-PIE",
        "-fno-pie",
        "-fno-rtti",
        "-frtti",
        "-fno-exceptions",
        "-fexceptions",
        "-funsigned-char",
        "-fsigned-char",
        "-fshort-wchar",
        "-fshort-enums",
        "-ffast-math",
        "-fno-fast-math",
        "-ffinite-math-only",
        "-fno-finite-math-only",
        "-fms-extensions",
        "-fms-compatibility",
        "-fgnu89-inline",
        "-fblocks",
        "-fobjc-arc",
        "-fobjc-weak",
        "-fno-objc-arc",
        "-fdelayed-template-parsing",
        "-fno-delayed-template-parsing",
        "-fthreadsafe-statics",
        "-fno-threadsafe-statics",
        "-fbuiltin",
        "-fno-builtin",
        "-ffreestanding",
        "-fhosted",
        "-fcommon",
        "-fno-common",
        "-fchar8_t",
        "-fno-char8_t",
        "-fsized-deallocation",
        "-fno-sized-deallocation",
        "-fdeclspec",
        "-fno-declspec",
        "-fpermissive",
    ];
    EXACT.contains(&flag)
        || flag.starts_with("-fopenmp")
        || flag.starts_with("-fms-compatibility-version=")
        || flag.starts_with("-fsanitize=")
        || flag.starts_with("-fno-sanitize=")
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
