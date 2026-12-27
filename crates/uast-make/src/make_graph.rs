use crate::make_expander::{expand, expand_recipe};
use crate::make_file::MakeFile;
use crate::make_recipe::{MakeRecipe, classify_recipe_line};
use crate::make_rule::MakeRule;
use crate::make_target::MakeTarget;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use uast_build::{
    BuildError, BuildGraph, BuildSystem, CompiledLanguage, CompilerInvocation, PlatformNames,
    Target, TargetKind, compiler_path, graph_location, graph_path, probe_may_run, split_words,
};

pub(crate) const HOST_TOOLCHAIN: &str = "//build/toolchain:host";

const UTILITY_TARGETS: [&str; 16] = [
    "clean",
    "distclean",
    "mostlyclean",
    "maintainer-clean",
    "install",
    "install-strip",
    "uninstall",
    "check",
    "test",
    "tests",
    "dist",
    "tags",
    "ctags",
    "help",
    "format",
    "fmt",
];

/// Builds the build graph of a parsed Makefile.
pub(crate) struct GraphBuilder<'a> {
    root: &'a Path,
    file: &'a MakeFile,
    rules: BTreeMap<String, MakeRule>,
    patterns: Vec<MakeRule>,
    emitted: BTreeSet<String>,
}

impl<'a> GraphBuilder<'a> {
    /// Builds the graph of `file` under `root`, with its build directory
    /// relative to `root`.
    pub(crate) fn build(
        file: &'a MakeFile,
        root: &'a Path,
        build_dir: &'a Path,
    ) -> Result<BuildGraph, BuildError> {
        let mut builder = Self {
            root,
            file,
            rules: BTreeMap::new(),
            patterns: Vec::new(),
            emitted: BTreeSet::new(),
        };
        for rule in &file.rules {
            if rule.is_pattern || rule.targets.iter().any(|target| target.contains('%')) {
                builder.patterns.push(rule.clone());
                continue;
            }
            for target in &rule.targets {
                let entry = builder
                    .rules
                    .entry(target.clone())
                    .or_insert_with(|| MakeRule {
                        targets: vec![target.clone()],
                        prerequisites: Vec::new(),
                        recipes: Vec::new(),
                        is_pattern: false,
                        source_file: rule.source_file.clone(),
                    });
                for prerequisite in &rule.prerequisites {
                    if !entry.prerequisites.contains(prerequisite) {
                        entry.prerequisites.push(prerequisite.clone());
                    }
                }
                for recipe in &rule.recipes {
                    if !entry.recipes.contains(recipe) {
                        entry.recipes.push(recipe.clone());
                    }
                }
            }
        }
        for name in builder.rules.keys() {
            if builder.should_emit(name) {
                builder.emitted.insert(name.clone());
            }
        }
        builder.validate_all_recipes()?;
        let mut targets = BTreeMap::new();
        for name in &builder.emitted {
            let item = builder.analyze_target(name)?;
            targets.insert(item.label(), into_target(item));
        }
        let default_targets = builder.default_targets(&targets);
        Ok(BuildGraph {
            system: BuildSystem::Make,
            build_dir: graph_path(root, build_dir),
            targets,
            default_targets,
            toolchains: BTreeMap::new(),
            platforms: PlatformNames::default(),
            configured: None,
            unknown: Vec::new(),
        })
    }

    fn should_emit(&self, name: &str) -> bool {
        if name.starts_with('.')
            || UTILITY_TARGETS.contains(&name)
            || is_object(name)
            || is_source_or_header(name)
        {
            return false;
        }
        if name == "all" {
            return self
                .rules
                .get(name)
                .is_some_and(|rule| !rule.recipes.is_empty());
        }
        if self.file.phony.contains(name)
            && self
                .rules
                .get(name)
                .is_some_and(|rule| rule.recipes.is_empty())
        {
            return false;
        }
        true
    }

    fn validate_all_recipes(&self) -> Result<(), BuildError> {
        for rule in &self.file.rules {
            if rule
                .targets
                .iter()
                .all(|target| UTILITY_TARGETS.contains(&target.as_str()) || target.starts_with('.'))
            {
                continue;
            }
            let target = &rule.targets[0];
            let is_pattern = rule.is_pattern || target.contains('%');
            let (representative, prerequisites, stem) = if is_pattern {
                let stem = "sample";
                let target = rule_target_with_stem(target, stem);
                let prerequisites: Vec<String> = rule
                    .prerequisites
                    .iter()
                    .map(|prerequisite| rule_target_with_stem(prerequisite, stem))
                    .collect();
                (target, prerequisites, stem.to_string())
            } else {
                (target.clone(), rule.prerequisites.clone(), String::new())
            };
            for recipe in &rule.recipes {
                let expanded = expand_recipe(
                    recipe,
                    &self.file.variables,
                    self.root,
                    &representative,
                    &prerequisites,
                    &stem,
                )?;
                classify_recipe_line(&expanded, rule, &representative)?;
            }
        }
        Ok(())
    }

    fn default_targets(&self, targets: &BTreeMap<String, Target>) -> Vec<String> {
        let goal = self
            .file
            .variables
            .get(".DEFAULT_GOAL")
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| self.file.default_goal.clone());
        let mut defaults = Vec::new();
        if let Some(goal) = goal {
            if self.emitted.contains(&goal) {
                defaults.push(format!("//:{goal}"));
            } else if let Some(rule) = self.rules.get(&goal) {
                for prerequisite in &rule.prerequisites {
                    if self.emitted.contains(prerequisite) {
                        let label = format!("//:{prerequisite}");
                        if !defaults.contains(&label) {
                            defaults.push(label);
                        }
                    }
                }
            }
            if defaults.is_empty() {
                defaults = targets.keys().cloned().collect();
            }
        } else {
            defaults = targets.keys().cloned().collect();
        }
        defaults
    }

    fn analyze_target(&self, name: &str) -> Result<MakeTarget, BuildError> {
        let rule = self.rules.get(name).ok_or_else(|| {
            BuildError::new(format!("Makefile: no rule was read for target {name}"))
        })?;
        let mut target = MakeTarget::new(name, TargetKind::Executable);
        let mut visiting = vec![name.to_string()];
        let mut shared_library = false;
        for recipe in &rule.recipes {
            let expanded = expand_recipe(
                recipe,
                &self.file.variables,
                self.root,
                name,
                &rule.prerequisites,
                "",
            )?;
            let command = classify_recipe_line(&expanded, rule, name)?;
            match command {
                MakeRecipe::Ignore => {}
                MakeRecipe::Compiler(invocation) => {
                    self.validate_compiler(&invocation, name, rule)?;
                    if invocation.shared {
                        shared_library = true;
                    }
                    apply_invocation(&mut target, self.root, &invocation);
                    for input in &invocation.inputs {
                        self.collect_input(input, &mut target, &mut visiting)?;
                    }
                    for output in &invocation.outputs {
                        target.add_output(self.location(output));
                    }
                }
                MakeRecipe::Archive {
                    output,
                    members,
                    flags,
                } => {
                    for flag in flags {
                        target.add_flag(flag);
                    }
                    if !output.is_empty() {
                        target.add_output(self.location(&output));
                    }
                    for member in &members {
                        self.collect_input(member, &mut target, &mut visiting)?;
                    }
                }
            }
        }
        for prerequisite in &rule.prerequisites {
            self.collect_input(prerequisite, &mut target, &mut visiting)?;
        }
        let kind = if is_static_library(name) {
            TargetKind::StaticLibrary
        } else if is_shared_library(name) || shared_library {
            TargetKind::SharedLibrary
        } else if rule.recipes.is_empty() && target.sources.is_empty() && !target.deps.is_empty() {
            TargetKind::Group
        } else {
            TargetKind::Executable
        };
        target.kind = kind;
        if target.outputs.is_empty() && kind != TargetKind::Group {
            target.add_output(self.location(name));
        }
        Ok(target)
    }

    fn validate_compiler(
        &self,
        invocation: &CompilerInvocation,
        target: &str,
        rule: &MakeRule,
    ) -> Result<(), BuildError> {
        if let Some(compiler) = compiler_path(&invocation.compiler, self.root) {
            probe_may_run(&compiler, self.root).map_err(|error| {
                BuildError::new(format!(
                    "{}: target \"{target}\": {error}",
                    rule.source_file
                ))
            })?;
        }
        Ok(())
    }

    fn location(&self, value: &str) -> String {
        graph_location(self.root, Path::new(""), value)
    }

    fn collect_input(
        &self,
        input: &str,
        target: &mut MakeTarget,
        visiting: &mut Vec<String>,
    ) -> Result<(), BuildError> {
        let input = input.trim();
        if input.is_empty() {
            return Ok(());
        }
        let key = input.strip_prefix("./").unwrap_or(input);
        if self.emitted.contains(key) {
            target.add_dep(format!("//:{key}"));
            return Ok(());
        }
        if visiting.iter().any(|active| active == key) {
            return Ok(());
        }
        if let Some(rule) = self.rules.get(key) {
            if UTILITY_TARGETS.contains(&key) || key.starts_with('.') {
                return Ok(());
            }
            let mut prerequisites = rule.prerequisites.clone();
            let implicit = if rule.recipes.is_empty() {
                self.match_pattern(key)
            } else {
                None
            };
            visiting.push(key.to_string());
            match implicit {
                Some((pattern_rule, stem)) => {
                    let substituted: Vec<String> = pattern_rule
                        .prerequisites
                        .iter()
                        .map(|prerequisite| rule_target_with_stem(prerequisite, &stem))
                        .collect();
                    for prerequisite in &substituted {
                        if !prerequisites.contains(prerequisite) {
                            prerequisites.push(prerequisite.clone());
                        }
                    }
                    self.apply_rule_recipes(
                        &pattern_rule,
                        key,
                        &substituted,
                        &stem,
                        target,
                        visiting,
                    )?;
                }
                None => {
                    self.apply_rule_recipes(rule, key, &rule.prerequisites, "", target, visiting)?;
                }
            }
            for prerequisite in &prerequisites {
                self.collect_input(prerequisite, target, visiting)?;
            }
            visiting.pop();
            return Ok(());
        }
        if let Some((pattern_rule, stem)) = self.match_pattern(key) {
            let substituted: Vec<String> = pattern_rule
                .prerequisites
                .iter()
                .map(|prerequisite| rule_target_with_stem(prerequisite, &stem))
                .collect();
            visiting.push(key.to_string());
            self.apply_rule_recipes(&pattern_rule, key, &substituted, &stem, target, visiting)?;
            for prerequisite in &substituted {
                self.collect_input(prerequisite, target, visiting)?;
            }
            visiting.pop();
            return Ok(());
        }
        if is_object(key) {
            self.apply_variable_flags(target)?;
            if let Some(source) = self.infer_object_source(key) {
                let location = self.location(&source);
                let header = CompiledLanguage::is_header(Path::new(&location));
                target.add_source(location, header);
            }
            return Ok(());
        }
        if is_source_or_header(key) {
            let location = self.location(key);
            let header = CompiledLanguage::is_header(Path::new(&location));
            target.add_source(location, header);
        }
        Ok(())
    }

    fn apply_rule_recipes(
        &self,
        rule: &MakeRule,
        target_name: &str,
        prerequisites: &[String],
        stem: &str,
        target: &mut MakeTarget,
        visiting: &mut Vec<String>,
    ) -> Result<(), BuildError> {
        for recipe in &rule.recipes {
            let expanded = expand_recipe(
                recipe,
                &self.file.variables,
                self.root,
                target_name,
                prerequisites,
                stem,
            )?;
            let command = classify_recipe_line(&expanded, rule, target_name)?;
            match command {
                MakeRecipe::Ignore => {}
                MakeRecipe::Compiler(invocation) => {
                    self.validate_compiler(&invocation, target_name, rule)?;
                    apply_invocation(target, self.root, &invocation);
                    for input in &invocation.inputs {
                        self.collect_input(input, target, visiting)?;
                    }
                }
                MakeRecipe::Archive {
                    output: _,
                    members,
                    flags,
                } => {
                    for flag in flags {
                        target.add_flag(flag);
                    }
                    for member in &members {
                        self.collect_input(member, target, visiting)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn apply_variable_flags(&self, target: &mut MakeTarget) -> Result<(), BuildError> {
        for name in ["CPPFLAGS", "CFLAGS", "CXXFLAGS"] {
            let Some(value) = self.file.variables.get(name) else {
                continue;
            };
            let expanded = expand(value, &self.file.variables, self.root)?;
            if expanded.trim().is_empty() {
                continue;
            }
            let mut words = vec!["cc".to_string()];
            words.extend(split_words(&expanded)?);
            let invocation = CompilerInvocation::parse(&words)
                .map_err(|error| BuildError::new(format!("Makefile: {name}: {error}")))?;
            apply_invocation(target, self.root, &invocation);
        }
        Ok(())
    }

    fn match_pattern(&self, key: &str) -> Option<(MakeRule, String)> {
        self.match_pattern_inner(key, &mut Vec::new())
    }

    fn match_pattern_inner(
        &self,
        key: &str,
        active: &mut Vec<(usize, String)>,
    ) -> Option<(MakeRule, String)> {
        let mut matched = None;
        'rules: for (rule_index, rule) in self.patterns.iter().enumerate() {
            // Make does not apply the same pattern rule twice in one
            // prerequisite chain, and a chain may not return to a target it
            // is already resolving.
            if active
                .iter()
                .any(|(active_rule, _)| *active_rule == rule_index)
            {
                continue;
            }
            for pattern in &rule.targets {
                let Some(stem) = match_pattern_word(pattern, key) else {
                    continue;
                };
                active.push((rule_index, key.to_string()));
                let applicable = rule.prerequisites.iter().all(|prerequisite| {
                    let substituted = rule_target_with_stem(prerequisite, &stem);
                    if self.root.join(&substituted).is_file()
                        || self.rules.contains_key(&substituted)
                        || self.emitted.contains(&substituted)
                    {
                        return true;
                    }
                    if active.iter().any(|(_, target)| target == &substituted) {
                        return false;
                    }
                    self.match_pattern_inner(&substituted, active).is_some()
                });
                active.pop();
                if applicable {
                    matched = Some((rule.clone(), stem));
                    break 'rules;
                }
            }
        }
        matched
    }

    fn infer_object_source(&self, key: &str) -> Option<String> {
        let path = Path::new(key);
        let stem = path.with_extension("");
        for extension in ["c", "cc", "cpp", "cxx", "c++", "C", "s", "S"] {
            let candidate = stem.with_extension(extension);
            if self.root.join(&candidate).is_file() {
                return Some(candidate.to_string_lossy().replace('\\', "/"));
            }
        }
        None
    }
}

fn apply_invocation(target: &mut MakeTarget, root: &Path, invocation: &CompilerInvocation) {
    for include in &invocation.includes {
        target.add_include(graph_location(root, Path::new(""), include));
    }
    for define in &invocation.defines {
        target.add_define(define.clone());
    }
    for flag in &invocation.flags {
        target.add_flag(flag.clone());
    }
}

fn into_target(item: MakeTarget) -> Target {
    let mut target = Target::new(item.kind, HOST_TOOLCHAIN);
    target.sources = item.sources;
    target.public = item.public;
    target.deps = item.deps;
    target.defines = item.defines;
    target.include_dirs = item.include_dirs;
    target.cflags = item.cflags;
    target.outputs = item.outputs;
    target
}

fn is_object(name: &str) -> bool {
    matches!(
        Path::new(name)
            .extension()
            .and_then(|extension| extension.to_str()),
        Some("o" | "obj" | "lo")
    )
}

fn is_source_or_header(name: &str) -> bool {
    let path = Path::new(name);
    CompiledLanguage::of_path(path).is_some() || CompiledLanguage::is_header(path)
}

fn is_static_library(name: &str) -> bool {
    matches!(
        Path::new(name)
            .extension()
            .and_then(|extension| extension.to_str()),
        Some("a")
    )
}

fn is_shared_library(name: &str) -> bool {
    matches!(
        Path::new(name)
            .extension()
            .and_then(|extension| extension.to_str()),
        Some("so" | "dylib" | "dll")
    ) || name.contains(".so.")
}

fn rule_target_with_stem(pattern: &str, stem: &str) -> String {
    match pattern.find('%') {
        Some(at) => format!("{}{}{}", &pattern[..at], stem, &pattern[at + 1..]),
        None => pattern.to_string(),
    }
}

fn match_pattern_word(pattern: &str, word: &str) -> Option<String> {
    match pattern.find('%') {
        Some(at) => {
            let prefix = &pattern[..at];
            let suffix = &pattern[at + 1..];
            let after_prefix = word.strip_prefix(prefix)?;
            let stem = after_prefix.strip_suffix(suffix)?;
            Some(stem.to_string())
        }
        None => (word == pattern).then(|| word.to_string()),
    }
}
