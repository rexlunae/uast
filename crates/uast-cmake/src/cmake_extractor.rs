use crate::cmake_command::CmakeCommand;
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
            self.execute(CmakeCommand {
                name: command.name,
                arguments,
            })?;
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

    fn expand_arguments(&self, arguments: &[String]) -> Result<Vec<String>, BuildError> {
        let mut expanded = Vec::new();
        for argument in arguments {
            let value = self.expand(argument)?;
            if value.is_empty() {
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
        self.expand_inner(input, &mut stack)
    }

    fn expand_inner(&self, input: &str, stack: &mut Vec<String>) -> Result<String, BuildError> {
        let chars: Vec<char> = input.chars().collect();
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
                    } else if chars[index + 1].is_ascii_alphabetic() || chars[index + 1] == '_' {
                        let start = index + 1;
                        let mut end = start;
                        while end < chars.len()
                            && (chars[end].is_ascii_alphanumeric() || chars[end] == '_')
                        {
                            end += 1;
                        }
                        let name: String = chars[start..end].iter().collect();
                        output.push_str(&self.variable_value(&name, stack)?);
                        index = end;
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
        let Some(value) = self.vars.get(name) else {
            return Ok(String::new());
        };
        if stack.iter().any(|active| active == name) {
            return Err(BuildError::new(format!(
                "CMakeLists.txt: variable {name} expands to itself"
            )));
        }
        stack.push(name.to_string());
        let expanded = self.expand_inner(value, stack)?;
        stack.pop();
        Ok(expanded)
    }

    fn evaluate_condition(&self, arguments: &[String]) -> Result<bool, BuildError> {
        let mut tokens = Vec::new();
        for argument in arguments {
            let expanded = self.expand(argument)?;
            push_condition_tokens(&mut tokens, &expanded);
        }
        if tokens.is_empty() {
            return Ok(false);
        }
        let mut position = 0;
        let value = self.evaluate_condition_or(&tokens, &mut position)?;
        if position != tokens.len() {
            return Err(BuildError::new(format!(
                "CMakeLists.txt: cannot read if condition: {}",
                arguments.join(" ")
            )));
        }
        Ok(value)
    }

    fn evaluate_condition_or(
        &self,
        tokens: &[String],
        position: &mut usize,
    ) -> Result<bool, BuildError> {
        let mut value = self.evaluate_condition_and(tokens, position)?;
        while tokens
            .get(*position)
            .is_some_and(|token| token.eq_ignore_ascii_case("OR"))
        {
            *position += 1;
            let right = self.evaluate_condition_and(tokens, position)?;
            value = value || right;
        }
        Ok(value)
    }

    fn evaluate_condition_and(
        &self,
        tokens: &[String],
        position: &mut usize,
    ) -> Result<bool, BuildError> {
        let mut value = self.evaluate_condition_unary(tokens, position)?;
        while tokens
            .get(*position)
            .is_some_and(|token| token.eq_ignore_ascii_case("AND"))
        {
            *position += 1;
            let right = self.evaluate_condition_unary(tokens, position)?;
            value = value && right;
        }
        Ok(value)
    }

    fn evaluate_condition_unary(
        &self,
        tokens: &[String],
        position: &mut usize,
    ) -> Result<bool, BuildError> {
        let Some(token) = tokens.get(*position).cloned() else {
            return Err(BuildError::new("CMakeLists.txt: incomplete if condition"));
        };
        if token.eq_ignore_ascii_case("NOT") {
            *position += 1;
            return Ok(!self.evaluate_condition_unary(tokens, position)?);
        }
        if token == "(" {
            *position += 1;
            let value = self.evaluate_condition_or(tokens, position)?;
            if tokens.get(*position).map(String::as_str) != Some(")") {
                return Err(BuildError::new(
                    "CMakeLists.txt: unclosed '(' in if condition",
                ));
            }
            *position += 1;
            return Ok(value);
        }
        if token.eq_ignore_ascii_case("DEFINED") {
            *position += 1;
            let name = condition_argument(tokens, position)?;
            return Ok(self.vars.contains_key(&name));
        }
        if token.eq_ignore_ascii_case("EXISTS") {
            *position += 1;
            let path = condition_argument(tokens, position)?;
            let base = self.root.join(&self.current_dir);
            return Ok(absolute_from(&base, Path::new(&path)).exists());
        }
        if token.eq_ignore_ascii_case("TARGET") {
            *position += 1;
            let name = condition_argument(tokens, position)?;
            return Ok(self.names.contains_key(&name) || self.aliases.contains_key(&name));
        }
        if token.eq_ignore_ascii_case("COMMAND") {
            *position += 1;
            let name = condition_argument(tokens, position)?;
            return Ok(is_known_command(&name));
        }
        self.evaluate_condition_comparison(tokens, position)
    }

    fn evaluate_condition_comparison(
        &self,
        tokens: &[String],
        position: &mut usize,
    ) -> Result<bool, BuildError> {
        let left_token = condition_argument(tokens, position)?;
        if let Some(operator) = tokens.get(*position).cloned()
            && is_comparison_operator(&operator)
        {
            *position += 1;
            let right_token = condition_argument(tokens, position)?;
            let left = self.condition_value(&left_token);
            let right = self.condition_value(&right_token);
            return compare_condition(&operator.to_ascii_uppercase(), &left, &right);
        }
        Ok(self.condition_truthy(&left_token))
    }

    fn condition_value(&self, token: &str) -> String {
        self.vars
            .get(token)
            .cloned()
            .unwrap_or_else(|| token.to_string())
    }

    fn condition_truthy(&self, token: &str) -> bool {
        let trimmed = token.trim();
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
        if let Some(value) = self.vars.get(token) {
            return condition_value_truthy(value);
        }
        false
    }

    fn execute(&mut self, command: CmakeCommand) -> Result<(), BuildError> {
        let name = command.name.to_ascii_lowercase();
        let args = command.arguments;
        match name.as_str() {
            "set" => {
                let Some(variable) = args.first() else {
                    return Ok(());
                };
                if args.len() == 1 {
                    self.vars.remove(variable);
                } else {
                    self.vars.insert(variable.clone(), args[1..].join(";"));
                }
            }
            "unset" => {
                if let Some(variable) = args.first() {
                    self.vars.remove(variable);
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
                if args.len() >= 3 && !self.vars.contains_key(&args[0]) {
                    self.vars.insert(args[0].clone(), args[2].clone());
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

    fn run_list(&mut self, args: &[String]) -> Result<(), BuildError> {
        if args.len() < 2 {
            return Ok(());
        }
        let operation = args[0].to_ascii_lowercase();
        let variable = &args[1];
        let existing = self.vars.get(variable).cloned().unwrap_or_default();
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

fn push_condition_tokens(tokens: &mut Vec<String>, text: &str) {
    let mut current = String::new();
    for character in text.chars() {
        if character == '(' || character == ')' {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            tokens.push(character.to_string());
        } else if character.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
}

fn condition_argument(tokens: &[String], position: &mut usize) -> Result<String, BuildError> {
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
    )
}

fn compare_condition(operator: &str, left: &str, right: &str) -> Result<bool, BuildError> {
    match operator {
        "STREQUAL" => Ok(left.trim() == right.trim()),
        "STRLESS" => Ok(left.trim() < right.trim()),
        "STRGREATER" => Ok(left.trim() > right.trim()),
        "STRLESS_EQUAL" => Ok(left.trim() <= right.trim()),
        "STRGREATER_EQUAL" => Ok(left.trim() >= right.trim()),
        _ => {
            let left_number = left.trim().parse::<f64>().map_err(|_| {
                BuildError::new(format!(
                    "CMakeLists.txt: if {operator} operand is not a number: {left}"
                ))
            })?;
            let right_number = right.trim().parse::<f64>().map_err(|_| {
                BuildError::new(format!(
                    "CMakeLists.txt: if {operator} operand is not a number: {right}"
                ))
            })?;
            Ok(match operator {
                "EQUAL" => left_number == right_number,
                "LESS" => left_number < right_number,
                "GREATER" => left_number > right_number,
                "LESS_EQUAL" => left_number <= right_number,
                "GREATER_EQUAL" => left_number >= right_number,
                _ => false,
            })
        }
    }
}

fn is_known_command(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "set"
            | "unset"
            | "project"
            | "option"
            | "list"
            | "add_subdirectory"
            | "add_library"
            | "add_executable"
            | "target_sources"
            | "target_include_directories"
            | "target_compile_definitions"
            | "target_compile_options"
            | "target_link_libraries"
    )
}
