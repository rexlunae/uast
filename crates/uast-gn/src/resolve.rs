//! From the targets and configs the files defined to what each target
//! compiles with: GN's configuration rules (GN reference, `configs`,
//! `public_configs`, `all_dependent_configs`).
use crate::{
    Error,
    flags::Flags,
    label::Label,
    loader::{BOOTSTRAP, Loader},
    output_conversion::OutputConversion,
    paths,
    target_def::TargetDef,
    tool_kind::ToolKind,
    value::Value,
    walk::Walk,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use uast_build::{Action, BuildGraph, BuildSystem, Target, Toolchain};

/// A path as the build graph gives it: relative to the root, or absolute
/// when it leaves the tree. As in GN, a system-absolute path inside the
/// tree at `root` (as `rebase_path(x, "")` makes) is the tree's own file.
fn tree_path(root: &str, path: &str) -> String {
    match path.strip_prefix("//") {
        Some(rest) => rest.to_string(),
        None => match path.strip_prefix(root).and_then(|r| r.strip_prefix('/')) {
            Some(rest) => rest.to_string(),
            None => path.to_string(),
        },
    }
}

fn strings(values: &crate::value::Members, var: &str) -> Vec<String> {
    match values.get(var) {
        Some(Value::List(items)) => items.iter().map(Value::to_interpolated).collect(),
        Some(Value::Str(s)) => vec![s.to_string()],
        _ => vec![],
    }
}

fn own_flags(root: &str, values: &crate::value::Members, dir: &str) -> Flags {
    Flags {
        defines: strings(values, "defines"),
        include_dirs: strings(values, "include_dirs")
            .iter()
            .map(|d| tree_path(root, paths::label_dir(&paths::resolve_dir(dir, d))))
            .collect(),
        cflags: strings(values, "cflags"),
        cflags_c: strings(values, "cflags_c"),
        cflags_cc: strings(values, "cflags_cc"),
        asmflags: strings(values, "asmflags"),
        rustflags: strings(values, "rustflags"),
    }
}

fn push_unique(into: &mut Vec<String>, seen: &mut HashSet<String>, items: &[String]) {
    for i in items {
        if seen.insert(i.clone()) {
            into.push(i.clone());
        }
    }
}

struct Resolver<'a, 'h> {
    loader: &'a Loader<'h>,
    config_flags: HashMap<String, Flags>,
    all_dependent: HashMap<String, Vec<Label>>,
    public: HashMap<String, Vec<Label>>,
}

impl Resolver<'_, '_> {
    fn target(&self, label: &Label, from: &Label) -> Result<&TargetDef, Error> {
        self.loader.targets.get(&label.to_string()).ok_or_else(|| {
            Error::new(format!(
                "{from} depends on {label}, which {}BUILD.gn does not define",
                label.dir
            ))
        })
    }

    /// What `generated_file` target `def` writes: its `contents`, or the
    /// metadata its `data_keys` collect from what it depends on, put out as
    /// its `output_conversion` says.
    fn generated(&self, def: &TargetDef) -> Result<String, Error> {
        let label = &def.label;
        let value = match (def.values.get("contents"), def.values.get("data_keys")) {
            (Some(_), Some(_)) => {
                return Err(Error::new(format!(
                    "{label} is a generated_file with both contents and data_keys"
                )));
            }
            (Some(contents), None) => contents.clone(),
            (None, Some(_)) => {
                let keys = strings(&def.values, "data_keys");
                let walk = strings(&def.values, "walk_keys");
                let rebase = match def.values.get("rebase") {
                    Some(Value::Str(s)) if !s.is_empty() => Some(paths::resolve_dir(&def.dir, s)),
                    _ => None,
                };
                let mut walked = HashSet::new();
                let mut found = vec![];
                let walk = Walk {
                    keys: &keys,
                    walk: &walk,
                    rebase: rebase.as_deref(),
                };
                self.metadata(def, &walk, true, &mut walked, &mut found)?;
                Value::list(found)
            }
            (None, None) => {
                return Err(Error::new(format!(
                    "{label} is a generated_file with neither contents nor data_keys"
                )));
            }
        };
        let conversion = match def.values.get("output_conversion") {
            None => OutputConversion::Default,
            Some(Value::Str(s)) => OutputConversion::from_name(s).ok_or_else(|| {
                Error::new(format!("{label}: {s:?} is not a valid output_conversion"))
            })?,
            Some(other) => {
                return Err(Error::new(format!(
                    "{label}: output_conversion is a {}, not a string",
                    other.type_name()
                )));
            }
        };
        crate::output::render(&value, conversion).map_err(|e| Error::new(format!("{label}: {e}")))
    }

    /// Collects the metadata under `walk.keys` of `def` (unless `deps_only`,
    /// for the generated_file itself) and of what it depends on, as GN
    /// walks it: a target's dependencies' first, in order (public, private,
    /// data), then its own; only the dependencies its `walk.walk` keys name
    /// when it sets any, and each target once.
    fn metadata(
        &self,
        def: &TargetDef,
        walk: &Walk<'_>,
        deps_only: bool,
        walked: &mut HashSet<String>,
        found: &mut Vec<Value>,
    ) -> Result<(), Error> {
        let label = &def.label;
        let mut own = vec![];
        // The dependencies to go into: an empty name stands for all.
        let mut next: Vec<String> = vec![];
        if deps_only {
            next.push(String::new());
        } else {
            let metadata = match def.values.get("metadata") {
                Some(Value::Scope(members, _)) => Some(members.clone()),
                _ => None,
            };
            let list = |key: &str| -> Result<Option<Vec<Value>>, Error> {
                match metadata.as_ref().and_then(|m| m.get(key)) {
                    None => Ok(None),
                    Some(Value::List(items)) => Ok(Some(items.to_vec())),
                    Some(other) => Err(Error::new(format!(
                        "{label}: metadata {key} is a {}, not a list",
                        other.type_name()
                    ))),
                }
            };
            for key in walk.keys {
                for item in list(key)?.unwrap_or_default() {
                    own.push(match walk.rebase {
                        Some(to) => self.rebased(&def.dir, &item, to),
                        None => item,
                    });
                }
            }
            let mut named = false;
            for key in walk.walk {
                if let Some(items) = list(key)? {
                    named = true;
                    for item in items {
                        next.push(item.to_interpolated());
                    }
                }
            }
            if !named {
                next.push(String::new());
            }
        }
        let all: Vec<&Label> = def
            .public_deps
            .iter()
            .chain(&def.deps)
            .chain(&def.data_deps)
            .collect();
        for name in next {
            if name.is_empty() {
                for dep in &all {
                    if walked.insert(dep.to_string()) {
                        self.metadata(self.target(dep, label)?, walk, false, walked, found)?;
                    }
                }
                break;
            }
            let wanted = Label::parse(&name, &def.dir, &label.toolchain)
                .map_err(|e| Error::new(format!("{label}: walk key {name:?}: {e}")))?;
            // A dependency left out, its directory not there for another
            // platform, is walked to nothing.
            if self.loader.is_missing(&wanted) {
                continue;
            }
            let Some(dep) = all.iter().find(|d| ***d == wanted) else {
                return Err(Error::new(format!(
                    "{label} walks {wanted}, which it does not depend on"
                )));
            };
            if walked.insert(dep.to_string()) {
                self.metadata(self.target(dep, label)?, walk, false, walked, found)?;
            }
        }
        found.extend(own);
        Ok(())
    }

    /// A metadata value of a target in `dir`, its paths made relative to
    /// directory `to`.
    fn rebased(&self, dir: &str, value: &Value, to: &str) -> Value {
        match value {
            Value::Str(s) => Value::str(&self.loader.rebase(dir, s, to, ".")),
            Value::List(items) => {
                Value::list(items.iter().map(|v| self.rebased(dir, v, to)).collect())
            }
            Value::Scope(members, _) => Value::scope(
                members
                    .iter()
                    .map(|(k, v)| (k.clone(), self.rebased(dir, v, to)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// A config's values: its own, then those of the configs it brings in.
    fn config(
        &mut self,
        label: &Label,
        from: &Label,
        stack: &mut Vec<String>,
    ) -> Result<Flags, Error> {
        let key = label.to_string();
        if let Some(f) = self.config_flags.get(&key) {
            return Ok(f.clone());
        }
        if stack.contains(&key) {
            return Err(Error::new(format!("config {key} brings itself in")));
        }
        let def = self.loader.configs.get(&key).ok_or_else(|| {
            Error::new(format!(
                "{from} uses config {label}, which {}BUILD.gn does not define",
                label.dir
            ))
        })?;
        let mut flags = own_flags(&self.loader.root_string(), &def.values, &def.dir);
        stack.push(key.clone());
        for sub in def.configs.clone() {
            let s = self.config(&sub, label, stack)?;
            flags.defines.extend(s.defines);
            flags.include_dirs.extend(s.include_dirs);
            flags.cflags.extend(s.cflags);
            flags.cflags_c.extend(s.cflags_c);
            flags.cflags_cc.extend(s.cflags_cc);
            flags.asmflags.extend(s.asmflags);
            flags.rustflags.extend(s.rustflags);
        }
        stack.pop();
        self.config_flags.insert(key, flags.clone());
        Ok(flags)
    }

    /// A target's `all_dependent_configs`, with those of everything it
    /// links.
    fn all_dependent(&mut self, label: &Label) -> Result<Vec<Label>, Error> {
        let key = label.to_string();
        if let Some(v) = self.all_dependent.get(&key) {
            return Ok(v.clone());
        }
        self.all_dependent.insert(key.clone(), vec![]);
        let def = self.target(label, label)?;
        let mut out = def.all_dependent_configs.clone();
        let deps: Vec<Label> = def.public_deps.iter().chain(&def.deps).cloned().collect();
        for d in deps {
            self.target(&d, label)?;
            let inherited = stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.all_dependent(&d))?;
            for c in inherited {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
        self.all_dependent.insert(key, out.clone());
        Ok(out)
    }

    /// A target's `public_configs`, with those its public dependencies pass
    /// on.
    fn public(&mut self, label: &Label) -> Result<Vec<Label>, Error> {
        let key = label.to_string();
        if let Some(v) = self.public.get(&key) {
            return Ok(v.clone());
        }
        self.public.insert(key.clone(), vec![]);
        let def = self.target(label, label)?;
        let mut out = def.public_configs.clone();
        for d in def.public_deps.clone() {
            self.target(&d, label)?;
            let inherited = stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.public(&d))?;
            for c in inherited {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
        self.public.insert(key, out.clone());
        Ok(out)
    }
}

impl Loader<'_> {
    /// The build graph the evaluated files describe.
    pub(crate) fn graph(&self) -> Result<BuildGraph, Error> {
        let mut r = Resolver {
            loader: self,
            config_flags: HashMap::new(),
            all_dependent: HashMap::new(),
            public: HashMap::new(),
        };
        let default = self.default_toolchain.clone();
        let root = self.root_string();
        let name = |l: &Label| l.display_with_default(&default);
        // As in GN, only what the default toolchain's targets reach is
        // built: a file loaded in another toolchain defines every target
        // in it there, and those nothing depends on may name dependencies
        // that toolchain never defines.
        let mut generated: HashSet<String> = HashSet::new();
        let mut pending: Vec<&TargetDef> = self
            .targets
            .values()
            .filter(|d| d.label.toolchain == default)
            .collect();
        while let Some(def) = pending.pop() {
            if !generated.insert(def.label.to_string()) {
                continue;
            }
            for d in def
                .public_deps
                .iter()
                .chain(&def.deps)
                .chain(&def.data_deps)
                .chain(&def.gen_deps)
                .chain(&def.validations)
            {
                let dep = r.target(d, &def.label)?;
                if !generated.contains(&d.to_string()) {
                    pending.push(dep);
                }
            }
        }
        let mut targets = BTreeMap::new();
        let mut default_targets = vec![];
        for def in self.targets.values() {
            if !generated.contains(&def.label.to_string()) {
                continue;
            }
            let label = &def.label;
            let mut target = Target::new(def.kind, def.label.toolchain.clone());
            let resolve_files = |var: &str| -> Vec<String> {
                strings(&def.values, var)
                    .iter()
                    .map(|s| tree_path(&root, &paths::resolve(&def.dir, s)))
                    .collect()
            };
            target.sources = resolve_files("sources");
            // As GN does, a source whose toolchain has no tool for its
            // kind is not compiled: an Objective-C++ file listed for every
            // platform is built only where the toolchain has `objcxx`. A
            // toolchain that defines no tools at all says nothing of which
            // it lacks.
            if matches!(
                def.kind,
                uast_build::TargetKind::Executable
                    | uast_build::TargetKind::SharedLibrary
                    | uast_build::TargetKind::StaticLibrary
                    | uast_build::TargetKind::SourceSet
                    | uast_build::TargetKind::LoadableModule
            ) && let Some(toolchain) = self
                .toolchain_defs
                .get(&def.label.toolchain)
                .filter(|toolchain| !toolchain.tools.is_empty())
            {
                target.sources.retain(|path| {
                    ToolKind::for_source(path)
                        .is_none_or(|tool| toolchain.tools.contains_key(&tool))
                });
            }
            if let Some(Value::Str(root_file)) = def.values.get("crate_root") {
                target.crate_root = Some(tree_path(&root, &paths::resolve(&def.dir, root_file)));
            }
            if let Some(Value::Str(n)) = def.values.get("crate_name") {
                target.crate_name = Some(n.to_string());
            }
            if let Some(Value::Str(n)) = def.values.get("output_name") {
                target.output_name = Some(n.to_string());
            }
            target.public = resolve_files("public");
            target.deps = def.deps.iter().map(name).collect();
            target.public_deps = def.public_deps.iter().map(name).collect();
            target.data_deps = def.data_deps.iter().map(name).collect();
            target.gen_deps = def.gen_deps.iter().map(name).collect();
            target.validations = def.validations.iter().map(name).collect();
            // An action takes its configurations' flags too, which its
            // arguments can name (`{{rustflags}}` and the like).
            if def.kind.compiles()
                || matches!(
                    def.kind,
                    uast_build::TargetKind::Action | uast_build::TargetKind::ActionForEach
                )
            {
                // Own configs, then its own dependent and public configs,
                // then those its dependencies pass on.
                let mut configs: Vec<Label> = vec![];
                let mut add = |c: &Label| {
                    if !configs.contains(c) {
                        configs.push(c.clone());
                    }
                };
                def.configs.iter().for_each(&mut add);
                def.all_dependent_configs.iter().for_each(&mut add);
                def.public_configs.iter().for_each(&mut add);
                for d in def.public_deps.iter().chain(&def.deps) {
                    r.target(d, label)?;
                    for c in r.all_dependent(d)? {
                        add(&c);
                    }
                    for c in r.public(d)? {
                        add(&c);
                    }
                }
                let own = own_flags(&root, &def.values, &def.dir);
                let mut all = vec![own];
                for c in &configs {
                    all.push(r.config(c, label, &mut vec![])?);
                }
                let (mut defines, mut seen_d) = (vec![], HashSet::new());
                let (mut includes, mut seen_i) = (vec![], HashSet::new());
                for f in all {
                    push_unique(&mut defines, &mut seen_d, &f.defines);
                    push_unique(&mut includes, &mut seen_i, &f.include_dirs);
                    target.cflags.extend(f.cflags);
                    target.cflags_c.extend(f.cflags_c);
                    target.cflags_cc.extend(f.cflags_cc);
                    target.asmflags.extend(f.asmflags);
                    target.rustflags.extend(f.rustflags);
                }
                target.defines = defines;
                target.include_dirs = includes;
            }
            for d in def
                .public_deps
                .iter()
                .chain(&def.deps)
                .chain(&def.data_deps)
                .chain(&def.gen_deps)
                .chain(&def.validations)
            {
                r.target(d, label)?;
            }
            let outputs = self
                .outputs_of(def)
                .map_err(|e| Error::new(format!("{label}: {e}")))?;
            target.outputs = outputs.iter().map(|o| tree_path(&root, o)).collect();
            if matches!(
                def.kind,
                uast_build::TargetKind::Action | uast_build::TargetKind::ActionForEach
            ) {
                let script = match def.values.get("script") {
                    Some(Value::Str(s)) => tree_path(&root, &paths::resolve(&def.dir, s)),
                    _ => return Err(Error::new(format!("{label} is an action with no script"))),
                };
                target.action = Some(Action {
                    script,
                    args: strings(&def.values, "args"),
                    inputs: resolve_files("inputs"),
                    sources: if def.kind == uast_build::TargetKind::ActionForEach {
                        target.sources.clone()
                    } else {
                        vec![]
                    },
                    outputs: target.outputs.clone(),
                    depfile: match def.values.get("depfile") {
                        Some(Value::Str(s)) => Some(s.to_string()),
                        _ => None,
                    },
                    response_file_contents: def
                        .values
                        .get("response_file_contents")
                        .map(|_| strings(&def.values, "response_file_contents")),
                });
            }
            if def.kind == uast_build::TargetKind::GeneratedFile {
                target.contents = Some(r.generated(def)?);
            }
            let key = name(label);
            if label.toolchain == default {
                default_targets.push(key.clone());
            }
            targets.insert(key, target);
        }
        let toolchains = self
            .toolchain_defs
            .iter()
            .filter(|(label, _)| self.by_label.contains_key(*label))
            .map(|(label, def)| {
                (
                    label.clone(),
                    Toolchain {
                        c: def
                            .tools
                            .get(&ToolKind::Cc)
                            .filter(|c| !c.is_empty())
                            .cloned(),
                        cxx: def
                            .tools
                            .get(&ToolKind::Cxx)
                            .filter(|c| !c.is_empty())
                            .cloned(),
                        asm: def
                            .tools
                            .get(&ToolKind::Asm)
                            .filter(|c| !c.is_empty())
                            .cloned(),
                    },
                )
            })
            .collect();
        Ok(BuildGraph {
            system: BuildSystem::Gn,
            build_dir: tree_path(&root, paths::label_dir(&self.settings.build_dir)),
            targets,
            default_targets,
            toolchains,
            platforms: self.platform_names(),
            configured: match self.configured_platform() {
                (Some(os), Some(cpu)) => Some(uast_build::Platform { os, cpu }),
                _ => None,
            },
            unknown: self.unknown.borrow().iter().cloned().collect(),
        })
    }

    /// The platforms the files read so far declare, with the one this
    /// evaluation is for, whether or not any file compares the target with
    /// it. Read as well when the evaluation stops partway.
    pub fn platform_names(&self) -> uast_build::PlatformNames {
        let mut names =
            crate::platform_scan::platform_names(self.files.values().map(|file| file.as_ref()));
        let (os, cpu) = self.configured_platform();
        names.os.extend(os);
        names.cpu.extend(cpu);
        names
    }

    /// The operating system and processor the default toolchain builds for,
    /// as `BUILDCONFIG.gn` left them: `target_os` and `target_cpu`, or,
    /// where the build leaves either empty, `current_os`/`current_cpu`, then
    /// the host's.
    fn configured_platform(&self) -> (Option<String>, Option<String>) {
        // The default toolchain is the first set up after the bootstrap one;
        // it is found by label only once its BUILDCONFIG.gn has run, and an
        // evaluation stopped in that file still has its arguments.
        let index = self
            .by_label
            .get(&self.default_toolchain)
            .copied()
            .or_else(|| (self.toolchains.len() > BOOTSTRAP + 1).then_some(BOOTSTRAP + 1));
        let scope = index.map(|index| {
            let toolchain = &self.toolchains[index];
            toolchain
                .base
                .clone()
                .unwrap_or_else(|| toolchain.pre.clone())
        });
        // With no toolchain set up yet, the build arguments read so far and
        // the host.
        let get = |name: &str| match &scope {
            Some(scope) => scope.get(name),
            None => self.args.get(name).cloned().or_else(|| match name {
                "host_os" => Some(Value::str(&self.settings.host_os)),
                "host_cpu" => Some(Value::str(&self.settings.host_cpu)),
                _ => None,
            }),
        };
        let first = |names: [&str; 3]| {
            names.iter().find_map(|name| match get(name) {
                Some(Value::Str(value)) if !value.is_empty() => Some(value.to_string()),
                _ => None,
            })
        };
        (
            first(["target_os", "current_os", "host_os"]),
            first(["target_cpu", "current_cpu", "host_cpu"]),
        )
    }
}
