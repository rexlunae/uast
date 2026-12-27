use crate::assign_op::AssignOp;
use crate::make_expander::expand;
use crate::make_file::MakeFile;
use crate::make_rule::MakeRule;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use uast_build::{BuildError, graph_path, lexical_absolute, normalize_lexically};

/// Reads a Makefile and its includes into variables and rules.
pub(crate) struct MakeParser {
    root: PathBuf,
    variables: BTreeMap<String, String>,
    rules: Vec<MakeRule>,
    phony: BTreeSet<String>,
    default_goal: Option<String>,
    visited: HashSet<PathBuf>,
    conditionals: Vec<(bool, bool)>,
    current_rules: Vec<usize>,
}

/// Reads the Makefile at `path` under tree `root`.
pub(crate) fn parse_makefile(path: &Path, root: &Path) -> Result<MakeFile, BuildError> {
    let root = lexical_absolute(root);
    let mut parser = MakeParser {
        root,
        variables: default_variables(),
        rules: Vec::new(),
        phony: BTreeSet::new(),
        default_goal: None,
        visited: HashSet::new(),
        conditionals: Vec::new(),
        current_rules: Vec::new(),
    };
    parser.parse_file(path)?;
    Ok(MakeFile {
        variables: parser.variables,
        rules: parser.rules,
        phony: parser.phony,
        default_goal: parser.default_goal,
    })
}

fn default_variables() -> BTreeMap<String, String> {
    let defaults = [
        ("CC", "cc"),
        ("CXX", "g++"),
        ("AR", "ar"),
        ("AS", "as"),
        ("RM", "rm -f"),
        ("CPPFLAGS", ""),
        ("CFLAGS", ""),
        ("CXXFLAGS", ""),
        ("LDFLAGS", ""),
        ("LDLIBS", ""),
        ("MAKE", "make"),
        ("SHELL", "/bin/sh"),
    ];
    defaults
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

impl MakeParser {
    fn parse_file(&mut self, path: &Path) -> Result<(), BuildError> {
        let key = normalize_lexically(path);
        if !self.visited.insert(key) {
            return Ok(());
        }
        let text = std::fs::read_to_string(path)
            .map_err(|error| BuildError::new(format!("cannot read {}: {error}", path.display())))?;
        let source_file = graph_path(&self.root, path);
        for line in logical_lines(&text) {
            if let Some(recipe) = line.strip_prefix('\t') {
                if !self.active() {
                    continue;
                }
                if self.current_rules.is_empty() {
                    if recipe.trim().is_empty() {
                        continue;
                    }
                    return Err(BuildError::new(format!(
                        "{source_file}: recipe line without a target: {recipe}"
                    )));
                }
                let indices = self.current_rules.clone();
                for index in indices {
                    self.rules[index].recipes.push(recipe.to_string());
                }
                continue;
            }
            let statement = strip_comment(&line);
            let statement = statement.trim();
            if statement.is_empty() {
                continue;
            }
            if self.handle_conditional(statement)? {
                continue;
            }
            if !self.active() {
                continue;
            }
            if statement.contains("$(shell")
                || statement.contains("${shell")
                || statement.contains('`')
            {
                return Err(BuildError::new(format!(
                    "{source_file}: opaque shell generator: {statement}"
                )));
            }
            let mut statement = statement;
            loop {
                if let Some(rest) = statement.strip_prefix("override ") {
                    statement = rest.trim_start();
                } else if let Some(rest) = statement.strip_prefix("export ") {
                    statement = rest.trim_start();
                } else if let Some(rest) = statement.strip_prefix("unexport ") {
                    statement = rest.trim_start();
                } else {
                    break;
                }
            }
            if statement.is_empty() {
                continue;
            }
            let mut words = statement.splitn(2, char::is_whitespace);
            let first = words.next().unwrap_or("");
            if matches!(first, "include" | "-include" | "sinclude") {
                let rest = words.next().unwrap_or("");
                self.include_files(rest, path, first == "include", &source_file)?;
                continue;
            }
            if first == "define" || first == "endef" {
                return Err(BuildError::new(format!(
                    "{source_file}: define blocks cannot be read declaratively"
                )));
            }
            if let Some((name, operator, value)) = split_assignment(statement) {
                self.assign(name, operator, value)?;
                continue;
            }
            self.read_rule(statement, &source_file)?;
        }
        Ok(())
    }

    fn active(&self) -> bool {
        self.conditionals.iter().all(|(_, active)| *active)
    }

    fn assign(
        &mut self,
        name: String,
        operator: AssignOp,
        value: String,
    ) -> Result<(), BuildError> {
        match operator {
            AssignOp::Conditional => {
                self.variables.entry(name).or_insert(value);
            }
            AssignOp::Append => {
                let expanded = expand(&value, &self.variables, &self.root)?;
                let entry = self.variables.entry(name).or_default();
                if !entry.is_empty() {
                    entry.push(' ');
                }
                entry.push_str(&expanded);
            }
            AssignOp::Recursive => {
                self.variables.insert(name, value);
            }
            AssignOp::Simple => {
                let expanded = expand(&value, &self.variables, &self.root)?;
                self.variables.insert(name, expanded);
            }
        }
        Ok(())
    }

    fn read_rule(&mut self, statement: &str, source_file: &str) -> Result<(), BuildError> {
        let Some((target_part, prerequisite_part)) = split_rule(statement) else {
            return Err(BuildError::new(format!(
                "{source_file}: cannot read Makefile line: {statement}"
            )));
        };
        let targets_text = expand(target_part, &self.variables, &self.root)?;
        let targets: Vec<String> = targets_text
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if targets.is_empty() {
            return Ok(());
        }
        let (prerequisite_text, inline_recipe) = match prerequisite_part.split_once(';') {
            Some((before, recipe)) => (before, Some(recipe.trim().to_string())),
            None => (prerequisite_part, None),
        };
        let prerequisite_text = prerequisite_text.split('|').next().unwrap_or("");
        let (target_pattern, prerequisite_text) = match split_rule(prerequisite_text) {
            Some((pattern, rest)) if pattern.contains('%') => {
                let expanded_pattern = expand(pattern.trim(), &self.variables, &self.root)?;
                (Some(expanded_pattern), rest)
            }
            _ => (None, prerequisite_text),
        };
        let expanded = expand(prerequisite_text, &self.variables, &self.root)?;
        let prerequisite_words: Vec<String> =
            expanded.split_whitespace().map(str::to_string).collect();
        if targets.len() == 1 && targets[0] == ".PHONY" {
            for target in &prerequisite_words {
                self.phony.insert(target.clone());
            }
            self.current_rules.clear();
            return Ok(());
        }
        if targets[0].starts_with('.') {
            self.current_rules.clear();
            return Ok(());
        }
        let mut recipes = Vec::new();
        if let Some(recipe) = inline_recipe
            && !recipe.is_empty()
        {
            recipes.push(recipe);
        }
        if let Some(pattern) = target_pattern {
            self.current_rules.clear();
            for target in &targets {
                let Some(stem) = pattern_stem(&pattern, target) else {
                    continue;
                };
                let prerequisites: Vec<String> = prerequisite_words
                    .iter()
                    .map(|prerequisite| replace_stem(prerequisite, &stem))
                    .collect();
                if self.default_goal.is_none() {
                    self.default_goal = Some(target.clone());
                }
                self.rules.push(MakeRule {
                    targets: vec![target.clone()],
                    prerequisites,
                    recipes: recipes.clone(),
                    is_pattern: false,
                    source_file: source_file.to_string(),
                });
                self.current_rules.push(self.rules.len() - 1);
            }
            return Ok(());
        }
        let prerequisites = prerequisite_words;
        let is_pattern = targets.iter().any(|target| target.contains('%'))
            || prerequisites
                .iter()
                .any(|prerequisite| prerequisite.contains('%'));
        if !is_pattern && self.default_goal.is_none() {
            self.default_goal = Some(targets[0].clone());
        }
        self.rules.push(MakeRule {
            targets,
            prerequisites,
            recipes,
            is_pattern,
            source_file: source_file.to_string(),
        });
        self.current_rules.clear();
        self.current_rules.push(self.rules.len() - 1);
        Ok(())
    }

    fn include_files(
        &mut self,
        rest: &str,
        including_file: &Path,
        required: bool,
        source_file: &str,
    ) -> Result<(), BuildError> {
        let expanded = expand(rest, &self.variables, &self.root)?;
        for name in expanded.split_whitespace() {
            let path = Path::new(name);
            let candidate = if path.is_absolute() {
                path.to_path_buf()
            } else {
                let under_root = self.root.join(path);
                if under_root.is_file() {
                    under_root
                } else if let Some(parent) = including_file.parent() {
                    parent.join(path)
                } else {
                    under_root
                }
            };
            if !candidate.is_file() {
                if required {
                    return Err(BuildError::new(format!(
                        "{source_file}: included Makefile {name} was not found"
                    )));
                }
                continue;
            }
            let saved_rules = self.current_rules.clone();
            self.parse_file(&candidate)?;
            self.current_rules = saved_rules;
        }
        Ok(())
    }

    fn handle_conditional(&mut self, statement: &str) -> Result<bool, BuildError> {
        let mut words = statement.split_whitespace();
        let Some(first) = words.next() else {
            return Ok(false);
        };
        match first {
            "ifeq" | "ifneq" | "ifdef" | "ifndef" => {
                let parent = self.active();
                let rest = statement[first.len()..].trim();
                let condition = self.evaluate_condition(first, rest)?;
                self.conditionals.push((parent, parent && condition));
                Ok(true)
            }
            "else" => {
                let Some((parent, taken)) = self.conditionals.last().copied() else {
                    return Err(BuildError::new("Makefile: else without if"));
                };
                let rest = statement["else".len()..].trim();
                let condition = if rest.is_empty() {
                    !taken
                } else {
                    let mut parts = rest.split_whitespace();
                    let keyword = parts.next().unwrap_or("");
                    let rest = rest[keyword.len()..].trim();
                    !taken && self.evaluate_condition(keyword, rest)?
                };
                if let Some(last) = self.conditionals.last_mut() {
                    last.1 = parent && condition;
                }
                Ok(true)
            }
            "endif" => {
                self.conditionals.pop();
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn evaluate_condition(&self, keyword: &str, rest: &str) -> Result<bool, BuildError> {
        match keyword {
            "ifdef" | "ifndef" => {
                let name = rest.trim();
                let defined = self
                    .variables
                    .get(name)
                    .is_some_and(|value| !value.trim().is_empty());
                Ok(if keyword == "ifndef" {
                    !defined
                } else {
                    defined
                })
            }
            "ifeq" | "ifneq" => {
                let (left, right) = split_condition(rest)?;
                let left = expand(&left, &self.variables, &self.root)?;
                let right = expand(&right, &self.variables, &self.root)?;
                let equal = left.trim() == right.trim();
                Ok(if keyword == "ifneq" { !equal } else { equal })
            }
            _ => Ok(false),
        }
    }
}

fn logical_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for raw in text.split_inclusive('\n') {
        let raw = raw.strip_suffix('\n').unwrap_or(raw);
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let trailing = raw
            .chars()
            .rev()
            .take_while(|character| *character == '\\')
            .count();
        if trailing % 2 == 1 {
            current.push_str(&raw[..raw.len().saturating_sub(1)]);
            current.push(' ');
        } else {
            current.push_str(raw);
            lines.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn strip_comment(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut output = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '\\' && index + 1 < chars.len() && chars[index + 1] == '#' {
            output.push('#');
            index += 2;
            continue;
        }
        if chars[index] == '#' {
            break;
        }
        output.push(chars[index]);
        index += 1;
    }
    output
}

fn split_assignment(line: &str) -> Option<(String, AssignOp, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '\\' => {
                index += 2;
                continue;
            }
            ':' => {
                if chars.get(index + 1) == Some(&'=') {
                    return Some(assignment_parts(&chars, index, 2, AssignOp::Simple));
                }
                if chars.get(index + 1) == Some(&':') && chars.get(index + 2) == Some(&'=') {
                    return Some(assignment_parts(&chars, index, 3, AssignOp::Simple));
                }
                return None;
            }
            '?' if chars.get(index + 1) == Some(&'=') => {
                return Some(assignment_parts(&chars, index, 2, AssignOp::Conditional));
            }
            '+' if chars.get(index + 1) == Some(&'=') => {
                return Some(assignment_parts(&chars, index, 2, AssignOp::Append));
            }
            '=' => {
                return Some(assignment_parts(&chars, index, 1, AssignOp::Recursive));
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn assignment_parts(
    chars: &[char],
    operator_at: usize,
    operator_length: usize,
    operator: AssignOp,
) -> (String, AssignOp, String) {
    let name: String = chars[..operator_at].iter().collect();
    let value: String = chars[operator_at + operator_length..].iter().collect();
    (name.trim().to_string(), operator, value.trim().to_string())
}

fn split_rule(line: &str) -> Option<(&str, &str)> {
    let mut escaped = false;
    for (index, character) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if character == ':' {
            return Some((&line[..index], &line[index + 1..]));
        }
    }
    None
}

fn pattern_stem(pattern: &str, word: &str) -> Option<String> {
    let at = pattern.find('%')?;
    let prefix = &pattern[..at];
    let suffix = &pattern[at + 1..];
    let rest = word.strip_prefix(prefix)?;
    let stem = rest.strip_suffix(suffix)?;
    Some(stem.to_string())
}

fn replace_stem(pattern: &str, stem: &str) -> String {
    match pattern.find('%') {
        Some(at) => format!("{}{}{}", &pattern[..at], stem, &pattern[at + 1..]),
        None => pattern.to_string(),
    }
}

fn split_condition(rest: &str) -> Result<(String, String), BuildError> {
    let rest = rest.trim();
    if let Some(inner) = rest
        .strip_prefix('(')
        .and_then(|value| value.strip_suffix(')'))
    {
        let chars: Vec<char> = inner.chars().collect();
        let mut depth = 0i32;
        for (index, character) in chars.iter().enumerate() {
            match character {
                '(' | '{' => depth += 1,
                ')' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    let left: String = chars[..index].iter().collect();
                    let right: String = chars[index + 1..].iter().collect();
                    return Ok((left.trim().to_string(), right.trim().to_string()));
                }
                _ => {}
            }
        }
        return Ok((inner.trim().to_string(), String::new()));
    }
    let words = uast_build::split_words(rest)?;
    let left = words.first().cloned().unwrap_or_default();
    let right = words.get(1).cloned().unwrap_or_default();
    Ok((left, right))
}
