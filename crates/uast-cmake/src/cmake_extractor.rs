use crate::cmake_argument::CmakeArgument;
use crate::cmake_conditional::CmakeConditional;
use crate::cmake_library_kind::CmakeLibraryKind;
use crate::cmake_parser::parse_commands;
use crate::cmake_paths::{is_truthy, push_unique, strip_generator_expression};
use crate::cmake_visibility::CmakeVisibility;
use crate::declared_target::DeclaredTarget;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use uast_build::{
    BuildError, Target, TargetKind, absolute_from, graph_location, lexical_absolute,
    normalize_lexically,
};

/// The toolchain label every CMake and Make target is built with.
pub(crate) const HOST_TOOLCHAIN: &str = "//build/toolchain:host";

/// Reads a project's `CMakeLists.txt` files into declared targets, then
/// resolves links and CMake usage requirements into build-graph targets.
pub(crate) struct CmakeExtractor {
    root: PathBuf,
    build_dir: PathBuf,
    vars: HashMap<String, String>,
    cache: HashMap<String, String>,
    current_dir: PathBuf,
    targets: BTreeMap<String, DeclaredTarget>,
    names: HashMap<String, String>,
    aliases: HashMap<String, String>,
    visited: HashSet<PathBuf>,
}

impl CmakeExtractor {
    /// Extracts the targets of project `root` configured for `build_dir`.
    pub(crate) fn extract(
        root: &Path,
        build_dir: &Path,
    ) -> Result<BTreeMap<String, Target>, BuildError> {
        let root = lexical_absolute(root);
        let build_dir = if build_dir.is_absolute() {
            normalize_lexically(build_dir)
        } else {
            normalize_lexically(&root.join(build_dir))
        };
        let mut extractor = Self {
            vars: HashMap::new(),
            cache: HashMap::new(),
            current_dir: PathBuf::new(),
            targets: BTreeMap::new(),
            names: HashMap::new(),
            aliases: HashMap::new(),
            visited: HashSet::new(),
            root,
            build_dir,
        };
        extractor.vars.insert(
            "CMAKE_SOURCE_DIR".into(),
            extractor.root.display().to_string(),
        );
        extractor.vars.insert(
            "PROJECT_SOURCE_DIR".into(),
            extractor.root.display().to_string(),
        );
        extractor.vars.insert(
            "CMAKE_BINARY_DIR".into(),
            extractor.build_dir.display().to_string(),
        );
        extractor.vars.insert(
            "PROJECT_BINARY_DIR".into(),
            extractor.build_dir.display().to_string(),
        );
        if cfg!(unix) {
            extractor.vars.insert("UNIX".into(), "1".into());
        }
        if cfg!(windows) {
            extractor.vars.insert("WIN32".into(), "1".into());
        }
        if cfg!(target_vendor = "apple") {
            extractor.vars.insert("APPLE".into(), "1".into());
        }
        if cfg!(target_env = "msvc") {
            extractor.vars.insert("MSVC".into(), "1".into());
        }
        extractor.parse_dir(PathBuf::new())?;
        extractor.finalize()
    }

    fn parse_dir(&mut self, relative: PathBuf) -> Result<(), BuildError> {
        let absolute = self.root.join(&relative);
        let file = absolute.join("CMakeLists.txt");
        let key = normalize_lexically(&file);
        if !self.visited.insert(key) {
            return Ok(());
        }
        let text = std::fs::read_to_string(&file)
            .map_err(|error| BuildError::new(format!("cannot read {}: {error}", file.display())))?;
        let saved_vars = self.vars.clone();
        let saved_dir = self.current_dir.clone();
        self.current_dir = relative.clone();
        let source_dir = self.root.join(&relative).display().to_string();
        let binary_dir = self.build_dir.join(&relative).display().to_string();
        self.vars
            .insert("CMAKE_CURRENT_SOURCE_DIR".into(), source_dir.clone());
        self.vars
            .insert("CMAKE_CURRENT_LIST_DIR".into(), source_dir);
        self.vars
            .insert("CMAKE_CURRENT_BINARY_DIR".into(), binary_dir);
        let commands = parse_commands(&text)
            .map_err(|error| BuildError::new(format!("{}: {error}", file.display())))?;
        let mut conditionals: Vec<CmakeConditional> = Vec::new();
        for command in commands {
            let name = command.name.to_ascii_lowercase();
            match name.as_str() {
                "if" => {
                    let parent_active = conditionals.iter().all(|conditional| conditional.active);
                    let active = if parent_active {
                        self.evaluate_condition(&command.arguments)?
                    } else {
                        false
                    };
                    conditionals.push(CmakeConditional {
                        parent_active,
                        active,
                        taken: active,
                    });
                    continue;
                }
                "elseif" => {
                    let Some(top) = conditionals.last().copied() else {
                        return Err(BuildError::new(format!(
                            "{}: elseif without if",
                            file.display()
                        )));
                    };
                    let active = if top.parent_active && !top.taken {
                        self.evaluate_condition(&command.arguments)?
                    } else {
                        false
                    };
                    if let Some(top) = conditionals.last_mut() {
                        top.active = active;
                        top.taken = top.taken || active;
                    }
                    continue;
                }
                "else" => {
                    if conditionals.is_empty() {
                        return Err(BuildError::new(format!(
                            "{}: else without if",
                            file.display()
                        )));
                    }
                    if let Some(top) = conditionals.last_mut() {
                        top.active = top.parent_active && !top.taken;
                        top.taken = true;
                    }
                    continue;
                }
                "endif" => {
                    if conditionals.pop().is_none() {
                        return Err(BuildError::new(format!(
                            "{}: endif without if",
                            file.display()
                        )));
                    }
                    continue;
                }
                _ => {}
            }
            if !conditionals.iter().all(|conditional| conditional.active) {
                continue;
            }
            let arguments = self.expand_arguments(&command.arguments)?;
            self.execute(command.name, arguments)?;
        }
        if !conditionals.is_empty() {
            return Err(BuildError::new(format!(
                "{}: if without endif",
                file.display()
            )));
        }
        self.vars = saved_vars;
        self.current_dir = saved_dir;
        Ok(())
    }

    fn expand_arguments(&self, arguments: &[CmakeArgument]) -> Result<Vec<String>, BuildError> {
        let mut expanded = Vec::new();
        for argument in arguments {
            let value = self.expand(&argument.text)?;
            if value.is_empty() {
                if argument.quoted {
                    expanded.push(String::new());
                }
                continue;
            }
            for part in value.split(';') {
                if !part.is_empty() {
                    expanded.push(part.to_string());
                }
            }
        }
        Ok(expanded)
    }

    fn expand(&self, input: &str) -> Result<String, BuildError> {
        let mut stack = Vec::new();
        self.expand_inner(input, &mut stack, true)
    }

    fn expand_inner(
        &self,
        input: &str,
        stack: &mut Vec<String>,
        escapes: bool,
    ) -> Result<String, BuildError> {
        let chars: Vec<char> = input.chars().collect();
        let mut output = String::new();
        let mut index = 0;
        while index < chars.len() {
            if escapes && chars[index] == '\\' {
                match chars.get(index + 1) {
                    Some('$') => {
                        output.push('$');
                        index += 2;
                        continue;
                    }
                    Some('\\') => {
                        output.push('\\');
                        index += 2;
                        continue;
                    }
                    _ => {}
                }
            }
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
                '<' => {
                    let start = index;
                    let mut depth = 0usize;
                    while index < chars.len() {
                        if chars[index] == '$' && index + 1 < chars.len() && chars[index + 1] == '<'
                        {
                            depth += 1;
                            index += 2;
                        } else if chars[index] == '>' {
                            depth = depth.saturating_sub(1);
                            index += 1;
                            if depth == 0 {
                                break;
                            }
                        } else {
                            index += 1;
                        }
                    }
                    output.extend(&chars[start..index]);
                }
                '{' => {
                    let (name, next) = matching_braced(&chars, index + 2)?;
                    index = next;
                    output.push_str(&self.variable_value(&name, stack)?);
                }
                _ => {
                    let rest: String = chars[index + 1..].iter().collect();
                    if let Some(after) = rest.strip_prefix("ENV{") {
                        let (name, consumed) = braced_prefix(after)?;
                        let value = std::env::var(&name).unwrap_or_default();
                        output.push_str(&value);
                        index += 1 + "ENV{".len() + consumed + 1;
                    } else if let Some(after) = rest.strip_prefix("CACHE{") {
                        let (name, consumed) = braced_prefix(after)?;
                        output.push_str(&self.cache_value(&name, stack)?);
                        index += 1 + "CACHE{".len() + consumed + 1;
                    } else {
                        output.push('$');
                        index += 1;
                    }
                }
            }
        }
        Ok(output)
    }

    fn variable_value(&self, name: &str, stack: &mut Vec<String>) -> Result<String, BuildError> {
        let Some(value) = self.lookup_variable(name) else {
            return Ok(String::new());
        };
        self.expand_stored_value(name, value, stack)
    }

    /// The value of a cache entry, ignoring any normal variable of the same
    /// name, as `$CACHE{NAME}` reads it.
    fn cache_value(&self, name: &str, stack: &mut Vec<String>) -> Result<String, BuildError> {
        let Some(value) = self.cache.get(name) else {
            return Ok(String::new());
        };
        self.expand_stored_value(name, value, stack)
    }

    fn expand_stored_value(
        &self,
        name: &str,
        value: &str,
        stack: &mut Vec<String>,
    ) -> Result<String, BuildError> {
        if stack.iter().any(|active| active == name) {
            return Err(BuildError::new(format!(
                "CMakeLists.txt: variable {name} expands to itself"
            )));
        }
        stack.push(name.to_string());
        let expanded = self.expand_inner(value, stack, false)?;
        stack.pop();
        Ok(expanded)
    }

    /// Resolves a variable the way `${NAME}` and `if(<NAME>)` do: a normal
    /// variable shadows a cache entry of the same name.
    fn lookup_variable(&self, name: &str) -> Option<&String> {
        self.vars.get(name).or_else(|| self.cache.get(name))
    }

    fn evaluate_condition(&self, arguments: &[CmakeArgument]) -> Result<bool, BuildError> {
        let mut tokens = Vec::new();
        for argument in arguments {
            let expanded = self.expand(&argument.text)?;
            push_condition_tokens(&mut tokens, argument.quoted, &expanded);
        }
        if tokens.is_empty() {
            return Ok(false);
        }
        let mut position = 0;
        let value = self.evaluate_condition_binary(&tokens, &mut position)?;
        if position != tokens.len() {
            let spelled: Vec<&str> = arguments
                .iter()
                .map(|argument| argument.text.as_str())
                .collect();
            return Err(BuildError::new(format!(
                "CMakeLists.txt: cannot read if condition: {}",
                spelled.join(" ")
            )));
        }
        Ok(value)
    }

    fn evaluate_condition_binary(
        &self,
        tokens: &[CmakeArgument],
        position: &mut usize,
    ) -> Result<bool, BuildError> {
        let mut value = self.evaluate_condition_unary(tokens, position)?;
        while let Some(token) = tokens.get(*position) {
            if token.quoted {
                break;
            }
            if token.text.eq_ignore_ascii_case("AND") {
                *position += 1;
                let right = self.evaluate_condition_unary(tokens, position)?;
                value = value && right;
            } else if token.text.eq_ignore_ascii_case("OR") {
                *position += 1;
                let right = self.evaluate_condition_unary(tokens, position)?;
                value = value || right;
            } else {
                break;
            }
        }
        Ok(value)
    }

    fn evaluate_condition_unary(
        &self,
        tokens: &[CmakeArgument],
        position: &mut usize,
    ) -> Result<bool, BuildError> {
        let Some(token) = tokens.get(*position).cloned() else {
            return Err(BuildError::new("CMakeLists.txt: incomplete if condition"));
        };
        if !token.quoted && token.text.eq_ignore_ascii_case("NOT") {
            *position += 1;
            return Ok(!self.evaluate_condition_unary(tokens, position)?);
        }
        if !token.quoted && token.text == "(" {
            *position += 1;
            let value = self.evaluate_condition_binary(tokens, position)?;
            let closed = tokens
                .get(*position)
                .is_some_and(|token| !token.quoted && token.text == ")");
            if !closed {
                return Err(BuildError::new(
                    "CMakeLists.txt: unclosed '(' in if condition",
                ));
            }
            *position += 1;
            return Ok(value);
        }
        if !token.quoted && token.text.eq_ignore_ascii_case("DEFINED") {
            *position += 1;
            let argument = condition_argument(tokens, position)?;
            return Ok(self.lookup_variable(&argument.text).is_some());
        }
        if !token.quoted && token.text.eq_ignore_ascii_case("EXISTS") {
            *position += 1;
            let argument = condition_argument(tokens, position)?;
            let base = self.root.join(&self.current_dir);
            return Ok(absolute_from(&base, Path::new(&argument.text)).exists());
        }
        if !token.quoted && token.text.eq_ignore_ascii_case("TARGET") {
            *position += 1;
            let argument = condition_argument(tokens, position)?;
            return Ok(self.names.contains_key(&argument.text)
                || self.aliases.contains_key(&argument.text));
        }
        if !token.quoted && token.text.eq_ignore_ascii_case("COMMAND") {
            *position += 1;
            let argument = condition_argument(tokens, position)?;
            return Ok(is_known_command(&argument.text));
        }
        self.evaluate_condition_comparison(tokens, position)
    }

    fn evaluate_condition_comparison(
        &self,
        tokens: &[CmakeArgument],
        position: &mut usize,
    ) -> Result<bool, BuildError> {
        let left_token = condition_argument(tokens, position)?;
        let operator = tokens
            .get(*position)
            .filter(|token| !token.quoted && is_comparison_operator(&token.text))
            .map(|token| token.text.to_ascii_uppercase());
        if let Some(operator) = operator {
            *position += 1;
            let right_token = condition_argument(tokens, position)?;
            return Ok(self.compare_condition(&operator, &left_token, &right_token));
        }
        Ok(self.condition_truthy(&left_token))
    }

    fn condition_value(&self, token: &CmakeArgument) -> String {
        if token.quoted {
            return token.text.clone();
        }
        self.lookup_variable(&token.text)
            .cloned()
            .unwrap_or_else(|| token.text.clone())
    }

    fn condition_truthy(&self, token: &CmakeArgument) -> bool {
        let trimmed = token.text.trim();
        let upper = trimmed.to_ascii_uppercase();
        if matches!(upper.as_str(), "1" | "ON" | "YES" | "TRUE" | "Y") {
            return true;
        }
        if matches!(
            upper.as_str(),
            "0" | "OFF" | "NO" | "FALSE" | "N" | "IGNORE" | "NOTFOUND" | ""
        ) || upper.ends_with("-NOTFOUND")
        {
            return false;
        }
        if let Ok(number) = trimmed.parse::<f64>() {
            return number != 0.0;
        }
        if token.quoted {
            return false;
        }
        if let Some(value) = self.lookup_variable(&token.text) {
            return condition_value_truthy(value);
        }
        false
    }

    fn compare_condition(
        &self,
        operator: &str,
        left_token: &CmakeArgument,
        right_token: &CmakeArgument,
    ) -> bool {
        let left = self.condition_value(left_token);
        if operator == "IN_LIST" {
            let Some(list) = self.lookup_variable(&right_token.text) else {
                return false;
            };
            return list.split(';').any(|item| item == left);
        }
        let right = self.condition_value(right_token);
        match operator {
            "STREQUAL" => left.trim() == right.trim(),
            "STRLESS" => left.trim() < right.trim(),
            "STRGREATER" => left.trim() > right.trim(),
            "STRLESS_EQUAL" => left.trim() <= right.trim(),
            "STRGREATER_EQUAL" => left.trim() >= right.trim(),
            "VERSION_EQUAL" => compare_versions(&left, &right).is_eq(),
            "VERSION_LESS" => compare_versions(&left, &right).is_lt(),
            "VERSION_GREATER" => compare_versions(&left, &right).is_gt(),
            "VERSION_LESS_EQUAL" => compare_versions(&left, &right).is_le(),
            "VERSION_GREATER_EQUAL" => compare_versions(&left, &right).is_ge(),
            // Regular expressions and file timestamps are not interpreted;
            // the guard degrades to false instead of aborting the load.
            "MATCHES" | "PATH_EQUAL" | "IS_NEWER_THAN" => false,
            _ => {
                let (Ok(left_number), Ok(right_number)) =
                    (left.trim().parse::<f64>(), right.trim().parse::<f64>())
                else {
                    return false;
                };
                match operator {
                    "EQUAL" => left_number == right_number,
                    "LESS" => left_number < right_number,
                    "GREATER" => left_number > right_number,
                    "LESS_EQUAL" => left_number <= right_number,
                    "GREATER_EQUAL" => left_number >= right_number,
                    _ => false,
                }
            }
        }
    }

    fn execute(&mut self, command: String, args: Vec<String>) -> Result<(), BuildError> {
        let name = command.to_ascii_lowercase();
        match name.as_str() {
            "set" => self.run_set(&args),
            "unset" => {
                if let Some(variable) = args.first() {
                    if args.get(1).is_some_and(|mode| mode == "CACHE") {
                        self.cache.remove(variable);
                    } else {
                        self.vars.remove(variable);
                    }
                }
            }
            "project" => {
                if let Some(project) = args.first() {
                    self.vars.insert("PROJECT_NAME".into(), project.clone());
                }
                let source = self.root.display().to_string();
                let binary = self.build_dir.display().to_string();
                self.vars.insert("PROJECT_SOURCE_DIR".into(), source);
                self.vars.insert("PROJECT_BINARY_DIR".into(), binary);
            }
            "option" => {
                if let Some(variable) = args.first()
                    && args.len() >= 2
                    && !self.vars.contains_key(variable)
                    && !self.cache.contains_key(variable)
                {
                    let initial = args.get(2).cloned().unwrap_or_else(|| "OFF".to_string());
                    self.cache.insert(variable.clone(), initial);
                }
            }
            "list" => self.run_list(&args)?,
            "add_subdirectory" => self.add_subdirectory(&args)?,
            "add_library" => self.declare_library(&args)?,
            "add_executable" => self.declare_executable(&args)?,
            "target_sources" => self.target_sources(&args)?,
            "target_include_directories" => self.target_include_directories(&args)?,
            "target_compile_definitions" => self.target_compile_definitions(&args)?,
            "target_compile_options" => self.target_compile_options(&args)?,
            "target_link_libraries" => self.target_link_libraries(&args)?,
            _ => {}
        }
        Ok(())
    }

    /// `set(<variable> <value>... [CACHE <type> <docstring> [FORCE]])`.
    /// A cache entry keeps the value arguments alone and, unless `FORCE` is
    /// given, an existing cache entry is left untouched.
    fn run_set(&mut self, args: &[String]) {
        let Some(variable) = args.first() else {
            return;
        };
        if args.len() == 1 {
            self.vars.remove(variable);
            return;
        }
        let cache_keyword = args
            .iter()
            .skip(1)
            .position(|argument| argument == "CACHE")
            .map(|offset| offset + 1);
        let Some(cache_index) = cache_keyword else {
            self.vars.insert(variable.clone(), args[1..].join(";"));
            return;
        };
        let force = args
            .get(cache_index + 3..)
            .is_some_and(|tail| tail.iter().any(|argument| argument == "FORCE"));
        if !force && self.cache.contains_key(variable) {
            return;
        }
        self.cache
            .insert(variable.clone(), args[1..cache_index].join(";"));
    }

    fn run_list(&mut self, args: &[String]) -> Result<(), BuildError> {
        if args.len() < 2 {
            return Ok(());
        }
        let operation = args[0].to_ascii_lowercase();
        let variable = &args[1];
        let existing = self.lookup_variable(variable).cloned().unwrap_or_default();
        let mut items: Vec<String> = if existing.is_empty() {
            Vec::new()
        } else {
            existing.split(';').map(str::to_string).collect()
        };
        match operation.as_str() {
            "append" => items.extend(args[2..].iter().cloned()),
            "prepend" => {
                let mut front = args[2..].to_vec();
                front.extend(items);
                items = front;
            }
            "remove_item" => items.retain(|item| !args[2..].contains(item)),
            _ => return Ok(()),
        }
        self.vars.insert(variable.clone(), items.join(";"));
        Ok(())
    }

    fn add_subdirectory(&mut self, args: &[String]) -> Result<(), BuildError> {
        let Some(directory) = args.first() else {
            return Err(BuildError::new(
                "CMakeLists.txt: add_subdirectory has no directory",
            ));
        };
        let base = self.root.join(&self.current_dir);
        let absolute = absolute_from(&base, Path::new(directory));
        let relative = normalize_lexically(&absolute)
            .strip_prefix(&self.root)
            .map(Path::to_path_buf)
            .map_err(|_| {
                BuildError::new(format!(
                    "CMakeLists.txt: add_subdirectory({directory}) leaves the project root"
                ))
            })?;
        self.parse_dir(relative)
    }

    fn source_item(&self, item: &str) -> Option<String> {
        let stripped = strip_generator_expression(item)?;
        if stripped.is_empty() {
            return None;
        }
        Some(graph_location(
            &self.root,
            &self.current_dir,
            stripped.trim(),
        ))
    }

    fn insert_declared(&mut self, target: DeclaredTarget, name: &str) -> Result<(), BuildError> {
        let label = target.label();
        if self.targets.contains_key(&label) {
            return Err(BuildError::new(format!(
                "CMakeLists.txt: target {name} is defined twice at {label}"
            )));
        }
        self.names.insert(name.to_string(), label.clone());
        self.targets.insert(label, target);
        Ok(())
    }

    fn target_keywords(args: &[String]) -> Vec<String> {
        args.iter().map(|arg| arg.to_ascii_uppercase()).collect()
    }

    fn declare_library(&mut self, args: &[String]) -> Result<(), BuildError> {
        let Some(name) = args.first() else {
            return Err(BuildError::new(
                "CMakeLists.txt: add_library has no target name",
            ));
        };
        let keywords = Self::target_keywords(&args[1..]);
        if let Some(position) = keywords.iter().position(|keyword| keyword == "ALIAS") {
            if let Some(target) = args.get(position + 2) {
                self.aliases.insert(name.clone(), target.clone());
            }
            return Ok(());
        }
        if name.contains("::") || keywords.iter().any(|keyword| keyword == "IMPORTED") {
            return Ok(());
        }
        let kind = keywords
            .iter()
            .find_map(|keyword| CmakeLibraryKind::from_keyword(keyword))
            .unwrap_or_else(|| {
                if self
                    .vars
                    .get("BUILD_SHARED_LIBS")
                    .is_some_and(|value| is_truthy(value))
                {
                    CmakeLibraryKind::Shared
                } else {
                    CmakeLibraryKind::Static
                }
            });
        let mut target =
            DeclaredTarget::new(name.clone(), self.current_dir.clone(), kind.target_kind());
        for (offset, item) in args[1..].iter().enumerate() {
            let keyword = keywords[offset].as_str();
            if CmakeLibraryKind::from_keyword(keyword).is_some()
                || matches!(
                    keyword,
                    "ALIAS"
                        | "IMPORTED"
                        | "EXCLUDE_FROM_ALL"
                        | "GLOBAL"
                        | "WIN32"
                        | "MACOSX_BUNDLE"
                )
            {
                continue;
            }
            if let Some(source) = self.source_item(item) {
                target.add_source(source);
            }
        }
        self.insert_declared(target, name)
    }

    fn declare_executable(&mut self, args: &[String]) -> Result<(), BuildError> {
        let Some(name) = args.first() else {
            return Err(BuildError::new(
                "CMakeLists.txt: add_executable has no target name",
            ));
        };
        let keywords = Self::target_keywords(&args[1..]);
        if let Some(position) = keywords.iter().position(|keyword| keyword == "ALIAS") {
            if let Some(target) = args.get(position + 2) {
                self.aliases.insert(name.clone(), target.clone());
            }
            return Ok(());
        }
        if name.contains("::") || keywords.iter().any(|keyword| keyword == "IMPORTED") {
            return Ok(());
        }
        let mut target = DeclaredTarget::new(
            name.clone(),
            self.current_dir.clone(),
            TargetKind::Executable,
        );
        for (offset, item) in args[1..].iter().enumerate() {
            let keyword = keywords[offset].as_str();
            if matches!(
                keyword,
                "ALIAS" | "IMPORTED" | "EXCLUDE_FROM_ALL" | "GLOBAL" | "WIN32" | "MACOSX_BUNDLE"
            ) {
                continue;
            }
            if let Some(source) = self.source_item(item) {
                target.add_source(source);
            }
        }
        self.insert_declared(target, name)
    }

    fn resolve_target_label(&self, name: &str) -> Result<Option<String>, BuildError> {
        let mut current = name.to_string();
        let mut seen = HashSet::new();
        while seen.insert(current.clone()) {
            if let Some(label) = self.names.get(&current) {
                return Ok(Some(label.clone()));
            }
            if let Some(alias) = self.aliases.get(&current) {
                current = alias.clone();
                continue;
            }
            return Ok(None);
        }
        Err(BuildError::new(format!(
            "CMakeLists.txt: alias cycle through {name:?}"
        )))
    }

    fn with_target(
        &mut self,
        name: &str,
        apply: impl FnOnce(&mut DeclaredTarget),
    ) -> Result<(), BuildError> {
        let label = self.resolve_target_label(name)?.ok_or_else(|| {
            BuildError::new(format!("CMakeLists.txt: target {name:?} is not defined"))
        })?;
        let target = self.targets.get_mut(&label).ok_or_else(|| {
            BuildError::new(format!("CMakeLists.txt: target {name:?} is not defined"))
        })?;
        apply(target);
        Ok(())
    }

    fn target_sources(&mut self, args: &[String]) -> Result<(), BuildError> {
        let Some(name) = args.first() else {
            return Err(BuildError::new(
                "CMakeLists.txt: target_sources has no target",
            ));
        };
        let mut visibility = CmakeVisibility::Private;
        let mut sources = Vec::new();
        for argument in &args[1..] {
            if let Some(parsed) = CmakeVisibility::from_keyword(argument) {
                visibility = parsed;
                continue;
            }
            if let Some(source) = self.source_item(argument) {
                sources.push(source);
            }
        }
        self.with_target(name, move |target| {
            for source in sources {
                if visibility == CmakeVisibility::Interface {
                    push_unique(&mut target.public, source.clone());
                }
                target.add_source(source);
            }
        })
    }

    fn target_include_directories(&mut self, args: &[String]) -> Result<(), BuildError> {
        let Some(name) = args.first() else {
            return Err(BuildError::new(
                "CMakeLists.txt: target_include_directories has no target",
            ));
        };
        let mut visibility = CmakeVisibility::Private;
        let mut includes = Vec::new();
        for argument in &args[1..] {
            if let Some(parsed) = CmakeVisibility::from_keyword(argument) {
                visibility = parsed;
                continue;
            }
            if matches!(argument.to_ascii_uppercase().as_str(), "SYSTEM" | "BEFORE") {
                continue;
            }
            if let Some(include) = self.source_item(argument) {
                includes.push(include);
            }
        }
        self.with_target(name, move |target| {
            for include in includes {
                target.add_include(include, visibility);
            }
        })
    }

    fn target_compile_definitions(&mut self, args: &[String]) -> Result<(), BuildError> {
        let Some(name) = args.first() else {
            return Err(BuildError::new(
                "CMakeLists.txt: target_compile_definitions has no target",
            ));
        };
        let mut visibility = CmakeVisibility::Private;
        let mut defines = Vec::new();
        for argument in &args[1..] {
            if let Some(parsed) = CmakeVisibility::from_keyword(argument) {
                visibility = parsed;
                continue;
            }
            let Some(value) = strip_generator_expression(argument) else {
                continue;
            };
            let define = value.strip_prefix("-D").unwrap_or(&value);
            if !define.is_empty() {
                defines.push(define.to_string());
            }
        }
        self.with_target(name, move |target| {
            for define in defines {
                target.add_define(define, visibility);
            }
        })
    }

    fn target_compile_options(&mut self, args: &[String]) -> Result<(), BuildError> {
        let Some(name) = args.first() else {
            return Err(BuildError::new(
                "CMakeLists.txt: target_compile_options has no target",
            ));
        };
        let mut options = Vec::new();
        for argument in &args[1..] {
            if CmakeVisibility::from_keyword(argument).is_some() {
                continue;
            }
            let Some(value) = strip_generator_expression(argument) else {
                continue;
            };
            if !value.is_empty() {
                options.push(value);
            }
        }
        self.with_target(name, move |target| {
            for option in options {
                push_unique(&mut target.cflags, option);
            }
        })
    }

    fn target_link_libraries(&mut self, args: &[String]) -> Result<(), BuildError> {
        let Some(name) = args.first() else {
            return Err(BuildError::new(
                "CMakeLists.txt: target_link_libraries has no target",
            ));
        };
        let mut visibility = CmakeVisibility::Private;
        let mut links = Vec::new();
        for argument in &args[1..] {
            if let Some(parsed) = CmakeVisibility::from_keyword(argument) {
                visibility = parsed;
                continue;
            }
            if matches!(
                argument.to_ascii_lowercase().as_str(),
                "debug" | "optimized" | "general"
            ) {
                continue;
            }
            let Some(value) = strip_generator_expression(argument) else {
                continue;
            };
            if value.is_empty() || value.starts_with('-') {
                continue;
            }
            links.push((value, visibility));
        }
        self.with_target(name, move |target| {
            for (link, visibility) in links {
                target.add_link(link, visibility);
            }
        })
    }

    fn resolved_links(
        &self,
    ) -> Result<BTreeMap<String, Vec<(String, CmakeVisibility)>>, BuildError> {
        let mut map = BTreeMap::new();
        for (label, declared) in &self.targets {
            let mut links = Vec::new();
            for (raw, visibility) in &declared.links {
                let Some(dependency) = self.resolve_target_label(raw)? else {
                    continue;
                };
                if dependency == *label {
                    continue;
                }
                if !links.iter().any(|(existing, existing_visibility)| {
                    existing == &dependency && existing_visibility == visibility
                }) {
                    links.push((dependency, *visibility));
                }
            }
            map.insert(label.clone(), links);
        }
        Ok(map)
    }

    fn interface_properties(
        &self,
        resolved: &BTreeMap<String, Vec<(String, CmakeVisibility)>>,
        label: &str,
        visiting: &mut Vec<String>,
    ) -> (Vec<String>, Vec<String>) {
        let Some(declared) = self.targets.get(label) else {
            return (Vec::new(), Vec::new());
        };
        let mut includes = Vec::new();
        let mut defines = Vec::new();
        for (include, visibility) in &declared.includes {
            if visibility.is_usage_requirement() {
                push_unique(&mut includes, include.clone());
            }
        }
        for (define, visibility) in &declared.defines {
            if visibility.is_usage_requirement() {
                push_unique(&mut defines, define.clone());
            }
        }
        if visiting.iter().any(|active| active == label) {
            return (includes, defines);
        }
        visiting.push(label.to_string());
        if let Some(links) = resolved.get(label) {
            for (dependency, visibility) in links {
                if visibility.is_usage_requirement() {
                    let (dependency_includes, dependency_defines) =
                        self.interface_properties(resolved, dependency, visiting);
                    for include in dependency_includes {
                        push_unique(&mut includes, include);
                    }
                    for define in dependency_defines {
                        push_unique(&mut defines, define);
                    }
                }
            }
        }
        visiting.pop();
        (includes, defines)
    }

    fn finalize(self) -> Result<BTreeMap<String, Target>, BuildError> {
        let resolved = self.resolved_links()?;
        let mut targets = BTreeMap::new();
        for (label, declared) in &self.targets {
            let mut target = Target::new(declared.kind, HOST_TOOLCHAIN);
            target.sources = declared.sources.clone();
            target.public = declared.public.clone();
            for (include, visibility) in &declared.includes {
                if visibility.applies_to_self() {
                    push_unique(&mut target.include_dirs, include.clone());
                }
            }
            for (define, visibility) in &declared.defines {
                if visibility.applies_to_self() {
                    push_unique(&mut target.defines, define.clone());
                }
            }
            if let Some(links) = resolved.get(label) {
                for (dependency, visibility) in links {
                    if visibility.is_usage_requirement() {
                        push_unique(&mut target.public_deps, dependency.clone());
                    } else {
                        push_unique(&mut target.deps, dependency.clone());
                    }
                    let (dependency_includes, dependency_defines) =
                        self.interface_properties(&resolved, dependency, &mut Vec::new());
                    for include in dependency_includes {
                        push_unique(&mut target.include_dirs, include);
                    }
                    for define in dependency_defines {
                        push_unique(&mut target.defines, define);
                    }
                }
            }
            target.cflags = declared.cflags.clone();
            target.outputs = declared.outputs.clone();
            targets.insert(label.clone(), target);
        }
        Ok(targets)
    }
}

fn matching_braced(chars: &[char], start: usize) -> Result<(String, usize), BuildError> {
    let mut depth = 1usize;
    let mut index = start;
    while index < chars.len() {
        if chars[index] == '{' {
            depth += 1;
        } else if chars[index] == '}' {
            depth -= 1;
            if depth == 0 {
                let name: String = chars[start..index].iter().collect();
                return Ok((name, index + 1));
            }
        }
        index += 1;
    }
    Err(BuildError::new(
        "CMakeLists.txt: unterminated variable reference",
    ))
}

fn braced_prefix(text: &str) -> Result<(String, usize), BuildError> {
    match text.find('}') {
        Some(close) => Ok((text[..close].to_string(), close)),
        None => Err(BuildError::new(
            "CMakeLists.txt: unterminated environment variable reference",
        )),
    }
}

fn push_condition_tokens(tokens: &mut Vec<CmakeArgument>, quoted: bool, text: &str) {
    if quoted {
        tokens.push(CmakeArgument::quoted(text.to_string()));
        return;
    }
    let mut current = String::new();
    for character in text.chars() {
        if character == '(' || character == ')' {
            if !current.is_empty() {
                tokens.push(CmakeArgument::unquoted(std::mem::take(&mut current)));
            }
            tokens.push(CmakeArgument::unquoted(character.to_string()));
        } else if character.is_whitespace() {
            if !current.is_empty() {
                tokens.push(CmakeArgument::unquoted(std::mem::take(&mut current)));
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        tokens.push(CmakeArgument::unquoted(current));
    }
}

fn condition_argument(
    tokens: &[CmakeArgument],
    position: &mut usize,
) -> Result<CmakeArgument, BuildError> {
    let Some(token) = tokens.get(*position) else {
        return Err(BuildError::new("CMakeLists.txt: incomplete if condition"));
    };
    *position += 1;
    Ok(token.clone())
}

fn condition_value_truthy(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let upper = trimmed.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "0" | "OFF" | "NO" | "FALSE" | "N" | "IGNORE" | "NOTFOUND"
    ) || upper.ends_with("-NOTFOUND")
    {
        return false;
    }
    if let Ok(number) = trimmed.parse::<f64>() {
        return number != 0.0;
    }
    true
}

fn is_comparison_operator(token: &str) -> bool {
    matches!(
        token.to_ascii_uppercase().as_str(),
        "EQUAL"
            | "LESS"
            | "GREATER"
            | "LESS_EQUAL"
            | "GREATER_EQUAL"
            | "STREQUAL"
            | "STRLESS"
            | "STRGREATER"
            | "STRLESS_EQUAL"
            | "STRGREATER_EQUAL"
            | "VERSION_EQUAL"
            | "VERSION_LESS"
            | "VERSION_GREATER"
            | "VERSION_LESS_EQUAL"
            | "VERSION_GREATER_EQUAL"
            | "IN_LIST"
            | "MATCHES"
            | "PATH_EQUAL"
            | "IS_NEWER_THAN"
    )
}

fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let left_parts = version_parts(left);
    let right_parts = version_parts(right);
    let length = left_parts.len().max(right_parts.len());
    for index in 0..length {
        let left_part = left_parts.get(index).copied().unwrap_or(0);
        let right_part = right_parts.get(index).copied().unwrap_or(0);
        match left_part.cmp(&right_part) {
            std::cmp::Ordering::Equal => {}
            ordering => return ordering,
        }
    }
    std::cmp::Ordering::Equal
}

fn version_parts(version: &str) -> Vec<u64> {
    let mut parts = Vec::new();
    for part in version.trim().split('.') {
        let digits: String = part
            .chars()
            .take_while(|character| character.is_ascii_digit())
            .collect();
        parts.push(digits.parse().unwrap_or(0));
        if digits.len() != part.len() {
            break;
        }
    }
    parts
}

fn is_known_command(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "add_compile_definitions"
            | "add_compile_options"
            | "add_custom_command"
            | "add_custom_target"
            | "add_definitions"
            | "add_dependencies"
            | "add_executable"
            | "add_library"
            | "add_link_options"
            | "add_subdirectory"
            | "add_test"
            | "aux_source_directory"
            | "block"
            | "break"
            | "build_command"
            | "build_name"
            | "cmake_file_api"
            | "cmake_host_system_information"
            | "cmake_instrumentation"
            | "cmake_language"
            | "cmake_minimum_required"
            | "cmake_parse_arguments"
            | "cmake_path"
            | "cmake_pkg_config"
            | "cmake_policy"
            | "configure_file"
            | "continue"
            | "create_test_sourcelist"
            | "ctest_build"
            | "ctest_configure"
            | "ctest_coverage"
            | "ctest_empty_binary_directory"
            | "ctest_memcheck"
            | "ctest_read_custom_files"
            | "ctest_run_script"
            | "ctest_sleep"
            | "ctest_start"
            | "ctest_submit"
            | "ctest_test"
            | "ctest_update"
            | "ctest_upload"
            | "define_property"
            | "else"
            | "elseif"
            | "enable_language"
            | "enable_testing"
            | "endblock"
            | "endforeach"
            | "endfunction"
            | "endif"
            | "endmacro"
            | "endwhile"
            | "exec_program"
            | "execute_process"
            | "export"
            | "export_library_dependencies"
            | "file"
            | "find_file"
            | "find_library"
            | "find_package"
            | "find_path"
            | "find_program"
            | "fltk_wrap_ui"
            | "foreach"
            | "function"
            | "get_cmake_property"
            | "get_directory_property"
            | "get_filename_component"
            | "get_property"
            | "get_source_file_property"
            | "get_target_property"
            | "get_test_property"
            | "if"
            | "include"
            | "include_directories"
            | "include_external_msproject"
            | "include_guard"
            | "include_regular_expression"
            | "install"
            | "install_files"
            | "install_programs"
            | "install_targets"
            | "link_directories"
            | "link_libraries"
            | "list"
            | "load_cache"
            | "load_command"
            | "macro"
            | "make_directory"
            | "mark_as_advanced"
            | "math"
            | "message"
            | "option"
            | "output_required_files"
            | "project"
            | "qt_wrap_cpp"
            | "qt_wrap_ui"
            | "remove"
            | "remove_definitions"
            | "return"
            | "separate_arguments"
            | "set"
            | "set_directory_properties"
            | "set_property"
            | "set_source_files_properties"
            | "set_target_properties"
            | "set_tests_properties"
            | "site_name"
            | "source_group"
            | "string"
            | "subdir_depends"
            | "subdirs"
            | "target_compile_definitions"
            | "target_compile_features"
            | "target_compile_options"
            | "target_include_directories"
            | "target_link_directories"
            | "target_link_libraries"
            | "target_link_options"
            | "target_precompile_headers"
            | "target_sources"
            | "try_compile"
            | "try_run"
            | "unset"
            | "use_mangled_mesa"
            | "utility_source"
            | "variable_requires"
            | "variable_watch"
            | "while"
            | "write_file"
    )
}
