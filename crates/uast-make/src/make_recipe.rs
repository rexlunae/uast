use crate::make_rule::MakeRule;
use std::path::Path;
use uast_build::{BuildError, CompiledLanguage, CompilerInvocation, split_words};

/// What one expanded Make recipe line is, declaratively.
#[derive(Debug, Clone)]
pub(crate) enum MakeRecipe {
    /// A compiler or linker command.
    Compiler(CompilerInvocation),
    /// An `ar` archive command.
    Archive {
        output: String,
        members: Vec<String>,
        flags: Vec<String>,
    },
    /// A line that does nothing declaratively.
    Ignore,
}

/// Classifies one expanded recipe line, refusing an opaque shell recipe
/// with the file, target and line named.
pub(crate) fn classify_recipe_line(
    expanded: &str,
    rule: &MakeRule,
    target: &str,
) -> Result<MakeRecipe, BuildError> {
    let mut line = expanded.trim();
    while let Some(first) = line.chars().next() {
        if matches!(first, '@' | '-' | '+') {
            line = line[first.len_utf8()..].trim_start();
        } else {
            break;
        }
    }
    if line.is_empty() || line.starts_with('#') {
        return Ok(MakeRecipe::Ignore);
    }
    if has_shell_operator(line) || line.contains('$') {
        return Err(opaque(rule, target, line));
    }
    let words = split_words(line).map_err(|_| opaque(rule, target, line))?;
    let Some(first) = words.first() else {
        return Ok(MakeRecipe::Ignore);
    };
    let basename = Path::new(first)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| first.clone());
    if is_opaque_program(&basename)
        || first.starts_with("./")
        || first.starts_with("../")
        || basename.ends_with(".sh")
        || basename.ends_with(".py")
    {
        return Err(opaque(rule, target, line));
    }
    if basename == "ar" || basename == "llvm-ar" || basename.ends_with("-ar") {
        if let Some((output, members, flags)) = parse_archive(&words) {
            return Ok(MakeRecipe::Archive {
                output,
                members,
                flags,
            });
        }
        return Err(opaque(rule, target, line));
    }
    let invocation = CompilerInvocation::parse(&words).map_err(|_| opaque(rule, target, line))?;
    let known = is_known_compiler(&basename);
    let has_input_kind = invocation.inputs.iter().any(|input| {
        CompiledLanguage::of_path(Path::new(input)).is_some()
            || matches!(
                Path::new(input)
                    .extension()
                    .and_then(|extension| extension.to_str()),
                Some("o" | "obj" | "a" | "so" | "dylib" | "dll")
            )
    });
    let has_flag_kind = invocation.flags.iter().any(|flag| {
        flag.starts_with("-std=")
            || matches!(
                flag.as_str(),
                "-MD" | "-MMD" | "-MP" | "-MF" | "-MT" | "-MQ" | "-include" | "-imacros"
            )
    });
    if !known
        && !invocation.compile_only
        && invocation.outputs.is_empty()
        && !invocation.shared
        && !has_input_kind
        && !has_flag_kind
    {
        return Err(opaque(rule, target, line));
    }
    Ok(MakeRecipe::Compiler(invocation))
}

fn opaque(rule: &MakeRule, target: &str, line: &str) -> BuildError {
    BuildError::new(format!(
        "{}: target \"{target}\" has an opaque shell recipe that cannot be read declaratively: {line}",
        rule.source_file
    ))
}

fn has_shell_operator(text: &str) -> bool {
    let characters: Vec<char> = text.chars().collect();
    let mut quote: Option<char> = None;
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        match quote {
            Some(delimiter) => {
                if character == delimiter {
                    quote = None;
                } else if character == '\\' && delimiter == '"' {
                    index += 1;
                }
            }
            None => match character {
                '\'' | '"' => quote = Some(character),
                '\\' => index += 1,
                '|' | '&' | ';' | '>' | '<' | '`' | '\n' => return true,
                _ => {}
            },
        }
        index += 1;
    }
    false
}

fn is_opaque_program(basename: &str) -> bool {
    matches!(
        basename,
        "sh" | "bash"
            | "dash"
            | "zsh"
            | "ksh"
            | "csh"
            | "fish"
            | "python"
            | "python2"
            | "python3"
            | "perl"
            | "ruby"
            | "node"
            | "awk"
            | "sed"
            | "grep"
            | "cat"
            | "echo"
            | "printf"
            | "cp"
            | "mv"
            | "rm"
            | "mkdir"
            | "touch"
            | "find"
            | "xargs"
            | "make"
            | "cmake"
            | "true"
            | "false"
            | "test"
            | "expr"
            | "install"
            | "ln"
            | "tar"
            | "gzip"
            | "head"
            | "tail"
            | "sort"
            | "uniq"
            | "cut"
            | "tr"
            | "env"
            | "for"
            | "while"
            | "if"
            | "case"
            | "do"
            | "done"
            | "then"
            | "fi"
    )
}

fn is_known_compiler(basename: &str) -> bool {
    let lower = basename.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cc" | "c++"
            | "gcc"
            | "g++"
            | "clang"
            | "clang++"
            | "cpp"
            | "ld"
            | "as"
            | "cl"
            | "icx"
            | "icpx"
            | "tcc"
    ) || lower.ends_with("-gcc")
        || lower.ends_with("-g++")
        || lower.ends_with("-cc")
        || lower.ends_with("-c++")
        || lower.ends_with("-clang")
        || lower.ends_with("-clang++")
}

fn parse_archive(words: &[String]) -> Option<(String, Vec<String>, Vec<String>)> {
    let mut flags = Vec::new();
    let mut output: Option<String> = None;
    let mut members = Vec::new();
    let mut seen_operation = false;
    for word in &words[1..] {
        if word.starts_with('-') {
            flags.push(word.clone());
        } else if !seen_operation && output.is_none() && is_archive_operation(word) {
            flags.push(word.clone());
            seen_operation = true;
        } else if output.is_none() {
            output = Some(word.clone());
        } else {
            members.push(word.clone());
        }
    }
    Some((output?, members, flags))
}

fn is_archive_operation(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|character| character.is_ascii_alphabetic())
        && word.chars().any(|character| {
            matches!(
                character,
                'r' | 'c' | 's' | 'q' | 'u' | 'd' | 'm' | 't' | 'x'
            )
        })
}
