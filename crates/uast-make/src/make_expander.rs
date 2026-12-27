use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uast_build::{BuildError, graph_path};

/// Expands Make variable references in `text`.
pub(crate) fn expand(
    text: &str,
    variables: &BTreeMap<String, String>,
    root: &Path,
) -> Result<String, BuildError> {
    let mut stack = Vec::new();
    expand_inner(text, variables, root, &mut stack, None)
}

/// Expands a recipe line with Make's automatic variables (`$@`, `$<`,
/// `$^` and `$*`).
pub(crate) fn expand_recipe(
    text: &str,
    variables: &BTreeMap<String, String>,
    root: &Path,
    target: &str,
    prerequisites: &[String],
    stem: &str,
) -> Result<String, BuildError> {
    let first = prerequisites.first().map(String::as_str).unwrap_or("");
    let mut stack = Vec::new();
    expand_inner(
        text,
        variables,
        root,
        &mut stack,
        Some((target, first, prerequisites, stem)),
    )
}

type Automatic<'a> = (&'a str, &'a str, &'a [String], &'a str);

fn expand_inner(
    text: &str,
    variables: &BTreeMap<String, String>,
    root: &Path,
    stack: &mut Vec<String>,
    automatic: Option<Automatic<'_>>,
) -> Result<String, BuildError> {
    if text.contains('`') {
        return Err(BuildError::new(
            "opaque shell generator: Makefile uses a backtick command substitution",
        ));
    }
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] != '$' {
            output.push(chars[index]);
            index += 1;
            continue;
        }
        if index + 1 >= chars.len() {
            output.push('$');
            break;
        }
        match chars[index + 1] {
            '$' => {
                output.push('$');
                index += 2;
            }
            '@' => {
                output.push_str(automatic.map_or("", |auto| auto.0));
                index += 2;
            }
            '<' => {
                output.push_str(automatic.map_or("", |auto| auto.1));
                index += 2;
            }
            '^' | '?' => {
                if let Some(auto) = automatic {
                    output.push_str(&auto.2.join(" "));
                }
                index += 2;
            }
            '*' => {
                output.push_str(automatic.map_or("", |auto| auto.3));
                index += 2;
            }
            '(' | '{' => {
                let open = chars[index + 1];
                let close = if open == '(' { ')' } else { '}' };
                let (inner, next) = matching_reference(&chars, index + 2, open, close)?;
                index = next;
                output.push_str(&evaluate(&inner, variables, root, stack, automatic)?);
            }
            _ => {
                output.push('$');
                index += 1;
            }
        }
    }
    Ok(output)
}

fn matching_reference(
    chars: &[char],
    start: usize,
    open: char,
    close: char,
) -> Result<(String, usize), BuildError> {
    let mut closing = vec![close];
    let mut index = start;
    while index < chars.len() {
        if chars[index] == '$' && index + 1 < chars.len() {
            if chars[index + 1] == '(' {
                closing.push(')');
                index += 2;
                continue;
            }
            if chars[index + 1] == '{' {
                closing.push('}');
                index += 2;
                continue;
            }
        }
        if Some(&chars[index]) == closing.last() {
            closing.pop();
            if closing.is_empty() {
                let inner: String = chars[start..index].iter().collect();
                return Ok((inner, index + 1));
            }
        }
        index += 1;
    }
    let _ = open;
    Err(BuildError::new("Makefile: unterminated variable reference"))
}

const FUNCTIONS: [&str; 32] = [
    "shell",
    "wildcard",
    "patsubst",
    "subst",
    "strip",
    "notdir",
    "basename",
    "dir",
    "addprefix",
    "addsuffix",
    "filter",
    "filter-out",
    "sort",
    "firstword",
    "lastword",
    "word",
    "words",
    "if",
    "foreach",
    "call",
    "eval",
    "abspath",
    "realpath",
    "or",
    "and",
    "origin",
    "flavor",
    "value",
    "error",
    "warning",
    "info",
    "join",
];

fn evaluate(
    inner: &str,
    variables: &BTreeMap<String, String>,
    root: &Path,
    stack: &mut Vec<String>,
    automatic: Option<Automatic<'_>>,
) -> Result<String, BuildError> {
    if let Some(value) = automatic_reference(inner, automatic) {
        return Ok(value);
    }
    if let Some((name, rest)) = function_call(inner) {
        return apply_function(name, rest, variables, root, stack, automatic);
    }
    let (variable, substitution) = match inner.find(':') {
        Some(index) if inner[index + 1..].contains('=') => {
            (&inner[..index], Some(&inner[index + 1..]))
        }
        _ => (inner, None),
    };
    let variable = if variable.contains('$') {
        expand_inner(variable, variables, root, stack, automatic)?
    } else {
        variable.to_string()
    };
    let value = variable_value(&variable, variables, root, stack, automatic)?;
    Ok(match substitution {
        Some(substitution) => apply_substitution(&value, substitution),
        None => value,
    })
}

fn automatic_reference(inner: &str, automatic: Option<Automatic<'_>>) -> Option<String> {
    let mut chars = inner.chars();
    let base = chars.next()?;
    if !matches!(base, '@' | '<' | '^' | '*' | '?') {
        return None;
    }
    let suffix: String = chars.collect();
    if !suffix.is_empty() && suffix != "D" && suffix != "F" {
        return None;
    }
    let Some(auto) = automatic else {
        return Some(String::new());
    };
    if base == '^' || base == '?' {
        let values: Vec<String> = auto
            .2
            .iter()
            .map(|item| apply_automatic_suffix(item, &suffix))
            .collect();
        return Some(values.join(" "));
    }
    let value = match base {
        '@' => auto.0,
        '<' => auto.1,
        '*' => auto.3,
        _ => "",
    };
    Some(apply_automatic_suffix(value, &suffix))
}

fn apply_automatic_suffix(value: &str, suffix: &str) -> String {
    match suffix {
        "D" => {
            let path = Path::new(value);
            match path.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => parent.display().to_string(),
                _ => ".".to_string(),
            }
        }
        "F" => Path::new(value)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| value.to_string()),
        _ => value.to_string(),
    }
}

fn function_call(inner: &str) -> Option<(&str, &str)> {
    let boundary = inner
        .find(|character: char| character.is_whitespace() || character == ',')
        .unwrap_or(inner.len());
    let name = &inner[..boundary];
    if !FUNCTIONS.contains(&name) {
        return None;
    }
    let rest = &inner[boundary..];
    let rest = if let Some(after) = rest.strip_prefix(',') {
        after
    } else {
        rest.trim_start()
    };
    Some((name, rest))
}

fn variable_value(
    name: &str,
    variables: &BTreeMap<String, String>,
    root: &Path,
    stack: &mut Vec<String>,
    automatic: Option<Automatic<'_>>,
) -> Result<String, BuildError> {
    let Some(value) = variables.get(name) else {
        return Ok(String::new());
    };
    if stack.iter().any(|active| active == name) {
        return Err(BuildError::new(format!(
            "Makefile: variable {name} expands to itself"
        )));
    }
    stack.push(name.to_string());
    let expanded = expand_inner(value, variables, root, stack, automatic)?;
    stack.pop();
    Ok(expanded)
}

fn apply_substitution(value: &str, substitution: &str) -> String {
    let Some((from, to)) = substitution.split_once('=') else {
        return value.to_string();
    };
    value
        .split_whitespace()
        .map(|word| replace_word(word, from, to))
        .collect::<Vec<_>>()
        .join(" ")
}

fn replace_word(word: &str, from: &str, to: &str) -> String {
    if from.contains('%') {
        pattern_replace(from, to, word).unwrap_or_else(|| word.to_string())
    } else if let Some(prefix) = word.strip_suffix(from) {
        format!("{prefix}{to}")
    } else {
        word.to_string()
    }
}

fn pattern_replace(pattern: &str, replacement: &str, word: &str) -> Option<String> {
    match pattern.find('%') {
        Some(at) => {
            let prefix = &pattern[..at];
            let suffix = &pattern[at + 1..];
            let after_prefix = word.strip_prefix(prefix)?;
            let middle = after_prefix.strip_suffix(suffix)?;
            if replacement.contains('%') {
                Some(replacement.replacen('%', middle, 1))
            } else {
                Some(replacement.to_string())
            }
        }
        None => (word == pattern).then(|| replacement.to_string()),
    }
}

fn apply_function(
    name: &str,
    rest: &str,
    variables: &BTreeMap<String, String>,
    root: &Path,
    stack: &mut Vec<String>,
    automatic: Option<Automatic<'_>>,
) -> Result<String, BuildError> {
    let expand_arg = |text: &str, stack: &mut Vec<String>| -> Result<String, BuildError> {
        expand_inner(text, variables, root, stack, automatic)
    };
    match name {
        "shell" => Err(BuildError::new(format!(
            "opaque shell generator: Makefile uses $(shell {rest})"
        ))),
        "wildcard" => {
            let patterns = expand_arg(rest, stack)?;
            let mut matches = Vec::new();
            for pattern in patterns.split_whitespace() {
                matches.extend(glob(root, pattern));
            }
            Ok(matches.join(" "))
        }
        "patsubst" => {
            let args = split_args(rest);
            if args.len() < 2 {
                return Ok(String::new());
            }
            let pattern = expand_arg(&args[0], stack)?;
            let replacement = expand_arg(&args[1], stack)?;
            let text = if args.len() > 2 {
                expand_arg(&args[2..].join(","), stack)?
            } else {
                String::new()
            };
            Ok(text
                .split_whitespace()
                .map(|word| {
                    pattern_replace(&pattern, &replacement, word)
                        .unwrap_or_else(|| word.to_string())
                })
                .collect::<Vec<_>>()
                .join(" "))
        }
        "subst" => {
            let args = split_args(rest);
            if args.len() < 2 {
                return Ok(String::new());
            }
            let from = expand_arg(&args[0], stack)?;
            let to = expand_arg(&args[1], stack)?;
            let text = if args.len() > 2 {
                expand_arg(&args[2..].join(","), stack)?
            } else {
                String::new()
            };
            Ok(text.replace(&from, &to))
        }
        "strip" => {
            let value = expand_arg(rest, stack)?;
            Ok(value.split_whitespace().collect::<Vec<_>>().join(" "))
        }
        "notdir" => {
            let value = expand_arg(rest, stack)?;
            Ok(value
                .split_whitespace()
                .map(|word| {
                    Path::new(word)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>()
                .join(" "))
        }
        "basename" => {
            let value = expand_arg(rest, stack)?;
            Ok(value
                .split_whitespace()
                .map(|word| {
                    let slash = word.rfind('/');
                    match word.rfind('.') {
                        Some(dot) if slash.is_none_or(|slash| dot > slash) => {
                            word[..dot].to_string()
                        }
                        _ => word.to_string(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" "))
        }
        "dir" => {
            let value = expand_arg(rest, stack)?;
            Ok(value
                .split_whitespace()
                .map(|word| match word.rfind('/') {
                    Some(index) => word[..=index].to_string(),
                    None => "./".to_string(),
                })
                .collect::<Vec<_>>()
                .join(" "))
        }
        "addprefix" | "addsuffix" => {
            let args = split_args(rest);
            if args.len() < 2 {
                return Ok(String::new());
            }
            let affix = expand_arg(&args[0], stack)?;
            let names = expand_arg(&args[1..].join(","), stack)?;
            Ok(names
                .split_whitespace()
                .map(|word| {
                    if name == "addprefix" {
                        format!("{affix}{word}")
                    } else {
                        format!("{word}{affix}")
                    }
                })
                .collect::<Vec<_>>()
                .join(" "))
        }
        "filter" | "filter-out" => {
            let args = split_args(rest);
            if args.len() < 2 {
                return Ok(String::new());
            }
            let patterns = expand_arg(&args[0], stack)?;
            let patterns: Vec<&str> = patterns.split_whitespace().collect();
            let words = expand_arg(&args[1..].join(","), stack)?;
            let keep = name == "filter";
            Ok(words
                .split_whitespace()
                .filter(|word| {
                    let matched = patterns
                        .iter()
                        .any(|pattern| pattern_replace(pattern, "", word).is_some());
                    matched == keep
                })
                .collect::<Vec<_>>()
                .join(" "))
        }
        "sort" => {
            let value = expand_arg(rest, stack)?;
            let unique: std::collections::BTreeSet<&str> = value.split_whitespace().collect();
            Ok(unique.into_iter().collect::<Vec<_>>().join(" "))
        }
        "firstword" | "lastword" => {
            let value = expand_arg(rest, stack)?;
            let words: Vec<&str> = value.split_whitespace().collect();
            let word = if name == "firstword" {
                words.first()
            } else {
                words.last()
            };
            Ok(word.copied().unwrap_or("").to_string())
        }
        "words" => {
            let value = expand_arg(rest, stack)?;
            Ok(value.split_whitespace().count().to_string())
        }
        "word" => {
            let args = split_args(rest);
            if args.len() < 2 {
                return Ok(String::new());
            }
            let position = expand_arg(&args[0], stack)?
                .trim()
                .parse::<usize>()
                .unwrap_or(0);
            let value = expand_arg(&args[1..].join(","), stack)?;
            if position == 0 {
                return Ok(String::new());
            }
            Ok(value
                .split_whitespace()
                .nth(position - 1)
                .unwrap_or("")
                .to_string())
        }
        "if" => {
            let args = split_args(rest);
            if args.len() < 2 {
                return Ok(String::new());
            }
            let condition = expand_arg(&args[0], stack)?;
            if !condition.trim().is_empty() {
                expand_arg(&args[1], stack)
            } else if args.len() > 2 {
                expand_arg(&args[2..].join(","), stack)
            } else {
                Ok(String::new())
            }
        }
        "foreach" => {
            let args = split_args(rest);
            if args.len() < 3 {
                return Ok(String::new());
            }
            let variable = expand_arg(&args[0], stack)?.trim().to_string();
            let list = expand_arg(&args[1], stack)?;
            let body = args[2..].join(",");
            let mut output = Vec::new();
            for word in list.split_whitespace() {
                let mut local = variables.clone();
                local.insert(variable.clone(), word.to_string());
                output.push(expand_inner(&body, &local, root, stack, automatic)?);
            }
            Ok(output.join(" "))
        }
        "abspath" | "realpath" => {
            let value = expand_arg(rest, stack)?;
            Ok(value
                .split_whitespace()
                .map(|word| {
                    let path = Path::new(word);
                    let absolute = if path.is_absolute() {
                        path.to_path_buf()
                    } else {
                        root.join(path)
                    };
                    absolute.display().to_string()
                })
                .collect::<Vec<_>>()
                .join(" "))
        }
        _ => Err(BuildError::new(format!(
            "Makefile: function {name} cannot be read declaratively"
        ))),
    }
}

fn split_args(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut args = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '$'
            && index + 1 < chars.len()
            && (chars[index + 1] == '(' || chars[index + 1] == '{')
        {
            current.push('$');
            current.push(chars[index + 1]);
            depth += 1;
            index += 2;
            continue;
        }
        let character = chars[index];
        if (character == ')' || character == '}') && depth > 0 {
            depth -= 1;
            current.push(character);
        } else if character == ',' && depth == 0 {
            args.push(std::mem::take(&mut current));
        } else {
            current.push(character);
        }
        index += 1;
    }
    args.push(current);
    args
}

fn glob(root: &Path, pattern: &str) -> Vec<String> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Vec::new();
    }
    let mut current: Vec<PathBuf> = vec![root.to_path_buf()];
    for component in pattern.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        let mut next = Vec::new();
        for base in &current {
            if component.contains('*') || component.contains('?') {
                let Ok(entries) = std::fs::read_dir(base) else {
                    continue;
                };
                let mut names: Vec<String> = entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .filter(|name| wildcard_match(component, name))
                    .collect();
                names.sort();
                for name in names {
                    next.push(base.join(name));
                }
            } else {
                let candidate = base.join(component);
                if candidate.exists() {
                    next.push(candidate);
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    current
        .into_iter()
        .filter(|path| path.exists())
        .map(|path| graph_path(root, &path))
        .collect()
}

fn wildcard_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let mut dp = vec![false; name.len() + 1];
    dp[0] = true;
    for character in pattern {
        if character == '*' {
            let mut seen = false;
            for slot in &mut dp {
                seen = seen || *slot;
                *slot = seen;
            }
        } else {
            for index in (1..=name.len()).rev() {
                dp[index] = dp[index - 1] && (character == '?' || name[index - 1] == character);
            }
            dp[0] = false;
        }
    }
    dp[name.len()]
}

#[cfg(test)]
mod tests {
    use super::{expand, expand_recipe};
    use std::collections::BTreeMap;

    #[test]
    fn variables_functions_and_automatic_names_expand() {
        let mut variables = BTreeMap::new();
        variables.insert("SOURCES".to_string(), "main.c lib.c".to_string());
        variables.insert("OBJECTS".to_string(), "$(SOURCES:.c=.o)".to_string());
        variables.insert("CFLAGS".to_string(), "-O2".to_string());
        let root = std::path::Path::new("/work");
        assert_eq!(
            expand(
                "$(OBJECTS) $(patsubst %.c,%.o,$(SOURCES))",
                &variables,
                root
            )
            .unwrap(),
            "main.o lib.o main.o lib.o"
        );
        let prerequisites = vec!["main.c".to_string(), "lib.c".to_string()];
        assert_eq!(
            expand_recipe(
                "cc $(CFLAGS) -o $@ $^ $<",
                &variables,
                root,
                "app",
                &prerequisites,
                ""
            )
            .unwrap(),
            "cc -O2 -o app main.c lib.c main.c"
        );
        assert!(expand("$(shell rm -rf /)", &variables, root).is_err());
    }
}
