use crate::c_units::unit_language::UnitLanguage;
use anyhow::{Context, Result, bail};
use std::path::{Component, Path, PathBuf};
use uast_build::Target;

/// The headers a compiler command line forces into every unit: `-include`
/// and its joined form `-include<header>`.
pub(crate) fn forced_includes(flags: &[String]) -> Vec<String> {
    let mut forced = vec![];
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        if flag == "-include" || flag == "--include" {
            if let Some(header) = rest.next() {
                forced.push(header.clone());
            }
        } else if let Some(header) = flag
            .strip_prefix("-include")
            .or_else(|| flag.strip_prefix("--include"))
            .filter(|header| !header.is_empty() && !header.starts_with('-'))
        {
            forced.push(header.to_string());
        }
    }
    forced
}

/// The compiler a toolchain command line runs, and the flags it gives it
/// that change what it predefines or where it searches: the command's own
/// options in their order, with `{{defines}}` and the flag placeholders
/// filled from `target` (assembly takes its assembler flags in place of the
/// compiler's).
pub fn invocation(
    command: &str,
    target: &Target,
    language: UnitLanguage,
) -> Result<(String, Vec<String>)> {
    invocation_in(command, target, language, None)
}

/// [`invocation`], with `{{include_dirs}}` filled in its place as `-I`
/// options for the target's include directories, read from `root`, when one
/// is given.
pub(crate) fn invocation_in(
    command: &str,
    target: &Target,
    language: UnitLanguage,
    root: Option<&Path>,
) -> Result<(String, Vec<String>)> {
    let words = words(command);
    let at = words
        .iter()
        .position(|w| is_compiler(w))
        .context("no C or C++ compiler in it")?;
    let mut flags = vec![];
    let mut templated = false;
    let mut rest = words[at + 1..].iter();
    while let Some(word) = rest.next() {
        match word.as_str() {
            "&&" | "||" | ";" | "|" => break,
            "-c" | "-MD" | "-MMD" => {}
            "-MF" | "-MT" | "-MQ" | "-o" => {
                rest.next();
            }
            _ if let Some(takes_next) = redirection(word) => {
                if takes_next {
                    rest.next();
                }
            }
            _ if word.starts_with('@') => {
                bail!("its options are in a response file ({word})")
            }
            _ if word.contains("{{") => {
                let Some(names) = placeholders(word) else {
                    continue;
                };
                templated = true;
                for name in names {
                    match name {
                        "defines" => flags.extend(target.defines.iter().map(|d| format!("-D{d}"))),
                        "cflags" if language != UnitLanguage::Assembly => {
                            flags.extend(target.cflags.iter().cloned())
                        }
                        "cflags_c" if language == UnitLanguage::C => {
                            flags.extend(target.cflags_c.iter().cloned())
                        }
                        "cflags_cc" if language == UnitLanguage::Cpp => {
                            flags.extend(target.cflags_cc.iter().cloned())
                        }
                        "asmflags" if language == UnitLanguage::Assembly => {
                            flags.extend(target.asmflags.iter().cloned())
                        }
                        "include_dirs" if let Some(root) = root => flags.extend(
                            target
                                .include_dirs
                                .iter()
                                .map(|d| format!("-I{}", root.join(d).display())),
                        ),
                        _ => {}
                    }
                }
            }
            _ => flags.push(word.clone()),
        }
    }
    if !templated {
        let mut given: Vec<String> = target
            .defines
            .iter()
            .map(|define| match define.starts_with('-') {
                true => define.clone(),
                false => format!("-D{define}"),
            })
            .collect();
        if language != UnitLanguage::Assembly {
            let computed = match language {
                UnitLanguage::C => !target.cflags_c.is_empty(),
                _ => !target.cflags_cc.is_empty(),
            };
            match language {
                UnitLanguage::C if computed => given.extend(target.cflags_c.iter().cloned()),
                UnitLanguage::C => given.extend(target.cflags.iter().cloned()),
                _ if computed => given.extend(target.cflags_cc.iter().cloned()),
                _ => given.extend(target.cflags.iter().cloned()),
            }
        }
        flags.splice(0..0, given);
    }
    Ok((words[at].clone(), flags))
}

/// Whether `word` is a shell redirection (`>`, `2>>`, `<`, `&>`, `2>&1`,
/// with or without its operand attached), and if so whether its operand is
/// the next word.
fn redirection(word: &str) -> Option<bool> {
    let rest = word.trim_start_matches(|c: char| c.is_ascii_digit());
    let operator = ["&>>", "&>", ">>", ">&", "<&", ">", "<"]
        .into_iter()
        .find(|o| rest.starts_with(o))?;
    Some(rest.len() == operator.len())
}

/// The names of the placeholders `word` is made of (`{{cflags}}{{cflags_c}}`),
/// or `None` when it holds anything else.
fn placeholders(word: &str) -> Option<Vec<&str>> {
    let mut names = vec![];
    let mut rest = word;
    while !rest.is_empty() {
        let inner = rest.strip_prefix("{{")?;
        let end = inner.find("}}")?;
        names.push(&inner[..end]);
        rest = &inner[end + 2..];
    }
    Some(names)
}

/// Whether `word` names a C or C++ compiler.
fn is_compiler(word: &str) -> bool {
    let name = word.rsplit('/').next().unwrap_or(word);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    matches!(name, "cc" | "c++" | "gcc" | "g++" | "clang" | "clang++")
        || versioned(name, "clang-")
        || versioned(name, "clang++-")
        || versioned(name, "gcc-")
        || versioned(name, "g++-")
        || name.ends_with("-gcc")
        || name.ends_with("-g++")
        || name.ends_with("-clang")
        || name.ends_with("-clang++")
}

/// Whether `name` is `prefix` and a version number, such as `clang++-18`.
fn versioned(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
}

/// A command line split into words, as a POSIX shell would (quotes and
/// backslashes).
fn words(command: &str) -> Vec<String> {
    let mut out = vec![];
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = command.chars();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => {
                if let Some(n) = chars.next() {
                    word.push(n);
                }
            }
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_word = true;
            }
            (None, '\\') => {
                if let Some(n) = chars.next() {
                    word.push(n);
                    in_word = true;
                }
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            (None, c) => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        out.push(word);
    }
    out
}

pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}
