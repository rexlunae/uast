//! From the targets and configs the files defined to what each target
//! compiles with: GN's configuration rules (GN reference, `configs`,
//! `public_configs`, `all_dependent_configs`).
use crate::{
    Error, flags::Flags, label::Label, loader::Loader, paths, target_def::TargetDef, value::Value,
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
            target.public = resolve_files("public");
            target.deps = def.deps.iter().map(name).collect();
            target.public_deps = def.public_deps.iter().map(name).collect();
            target.data_deps = def.data_deps.iter().map(name).collect();
            target.gen_deps = def.gen_deps.iter().map(name).collect();
            target.validations = def.validations.iter().map(name).collect();
            if def.kind.compiles() {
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
                        c: def.tools.get("cc").cloned(),
                        cxx: def.tools.get("cxx").cloned(),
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
        })
    }
}
