//! Evaluates a GN build the way `gn gen` does, from its files alone: `.gn`,
//! the build arguments, `BUILDCONFIG.gn` once per toolchain, and then every
//! `BUILD.gn` the root one reaches through its targets' dependencies.
use crate::{
    Caller, Error, Host, Settings,
    config_def::ConfigDef,
    frame::Frame,
    label::Label,
    parsed_file::ParsedFile,
    paths,
    scope::Scope,
    syntax,
    target_def::TargetDef,
    toolchain_def::ToolchainDef,
    toolchain_state::ToolchainState,
    value::{Members, Value},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::PathBuf,
    rc::Rc,
};

/// The evaluator's state.
pub(crate) struct Loader<'h> {
    pub settings: Settings,
    pub host: &'h mut dyn Host,
    pub files: HashMap<String, Rc<ParsedFile>>,
    /// The variables `.gn` set.
    pub dotfile: Members,
    /// The build arguments: `.gn`'s `default_args` under `args.gn`.
    pub args: HashMap<Rc<str>, Value>,
    pub toolchains: Vec<ToolchainState>,
    pub by_label: HashMap<String, usize>,
    pub default_toolchain: String,
    pub toolchain_defs: HashMap<String, ToolchainDef>,
    /// The toolchain being defined, while its block runs.
    pub building_toolchain: Option<ToolchainDef>,
    /// Targets by label, toolchain included.
    pub targets: BTreeMap<String, TargetDef>,
    /// Configs by label, toolchain included.
    pub configs: HashMap<String, ConfigDef>,
    loaded: HashSet<(String, usize)>,
    /// Directories whose `BUILD.gn` the checkout does not have, by the
    /// toolchain they were asked for in, for a platform other than the
    /// machine's: what depends on what they define goes on without it.
    missing: HashSet<(String, String)>,
    /// Why a `BUILD.gn` being run for a platform other than the machine's
    /// stopped in a way that says the directory is not for that platform
    /// here (a file it imports the checkout does not have; an assert of its
    /// own), while the error goes up to [`Self::load_build_file`], which
    /// then leaves the directory out as a missing one is.
    pub(crate) left_out: Option<String>,
    /// What each `BUILD.gn` running for another platform added so far,
    /// innermost last (a toolchain's file runs inside another's).
    pub(crate) journals: Vec<crate::journal::Journal>,
    /// The directories (with their toolchain's label) never left out for
    /// another platform: the root of the build and the file defining the
    /// default toolchain.
    essential: HashSet<(String, String)>,
    queue: VecDeque<(String, String, String)>,
    /// Targets the build needs: the default toolchain's, and what they
    /// reach (GN's `should_generate`). Only these have their dependencies'
    /// files loaded.
    wanted: HashSet<String>,
    /// Wanted targets whose dependencies have been asked for.
    expanded: HashSet<String>,
    /// Files `write_file` wrote, by source-absolute path.
    pub written: HashMap<String, String>,
    /// Of those, the ones written from what the machine could not say,
    /// with why: what `read_file` reads back from them is unknown too.
    pub(crate) written_unknown: HashMap<String, std::rc::Rc<str>>,
    /// The `invoker` of each template running, innermost last, with the
    /// scope it was called from: as in GN, what `invoker` itself lacks is
    /// looked up there.
    pub invokers: Vec<(u32, Scope, Frame)>,
    /// The id the next template's `invoker` gets.
    pub next_invoker: u32,
    /// The names of the templates running, innermost last. A template
    /// named for a target type (Chromium's `executable`) that calls that
    /// type gets the built-in target: in GN, a template's closure is taken
    /// before the template is added, so it never sees itself.
    pub expanding: Vec<String>,
    /// The variables of the `foreach` loops running, innermost last.
    pub looping: Vec<String>,
    /// What the evaluation went on without knowing, for a platform other
    /// than the machine's, each with where it was asked.
    pub unknown: std::cell::RefCell<std::collections::BTreeSet<String>>,
    /// Arguments already evaluated for the call about to take them, by
    /// file and node: each is evaluated once.
    pub given: HashMap<(usize, uast_core::NodeId), Value>,
}

/// The toolchain `.gn`, `args.gn` and their imports are read in: it has no
/// arguments and no `BUILDCONFIG.gn`.
pub(crate) const BOOTSTRAP: usize = 0;

impl<'h> Loader<'h> {
    /// Member `name` of the scope value `members`. An `invoker` falls back
    /// to the scope its template was called from, as GN's does; any other
    /// scope value has only its own members.
    pub fn member(&self, members: &Members, caller: Caller, name: &str) -> Option<Value> {
        if let Some(v) = members.get(name) {
            return Some(v.clone());
        }
        let id = caller.0?;
        let (_, scope, frame) = self.invokers.iter().rev().find(|(i, ..)| *i == id)?;
        self.lookup(frame, scope, name)
    }

    pub fn new(settings: Settings, host: &'h mut dyn Host) -> Self {
        let bootstrap = ToolchainState {
            label: String::new(),
            overrides: HashMap::new(),
            pre: Scope::new(None),
            base: Some(Scope::new(None)),
            imports: HashMap::new(),
            out_dir: paths::label_dir(&settings.build_dir).to_string(),
        };
        Self {
            settings,
            host,
            files: HashMap::new(),
            dotfile: Members::new(),
            args: HashMap::new(),
            toolchains: vec![bootstrap],
            by_label: HashMap::new(),
            default_toolchain: String::new(),
            toolchain_defs: HashMap::new(),
            building_toolchain: None,
            targets: BTreeMap::new(),
            configs: HashMap::new(),
            loaded: HashSet::new(),
            missing: HashSet::new(),
            left_out: None,
            journals: vec![],
            essential: HashSet::new(),
            queue: VecDeque::new(),
            wanted: HashSet::new(),
            expanded: HashSet::new(),
            written: HashMap::new(),
            written_unknown: HashMap::new(),
            invokers: Vec::new(),
            next_invoker: 0,
            expanding: Vec::new(),
            looping: Vec::new(),
            unknown: Default::default(),
            given: HashMap::new(),
        }
    }

    /// The system path of a source-absolute or system-absolute path.
    pub fn system_path(&self, path: &str) -> PathBuf {
        match path.strip_prefix("//") {
            Some(rest) => self.settings.root.join(rest),
            None => PathBuf::from(path),
        }
    }

    /// The root of the source tree as a system path, without a trailing `/`.
    pub fn root_string(&self) -> String {
        let root = self.settings.root.display().to_string();
        root.trim_end_matches('/').to_string()
    }

    /// The file named `name` (source-absolute), read and parsed once.
    pub fn file(&mut self, name: &str) -> Result<Rc<ParsedFile>, Error> {
        if let Some(file) = self.files.get(name) {
            return Ok(file.clone());
        }
        let path = self.system_path(name);
        let source = self.host.read(&path).map_err(Error::new)?;
        let tree = syntax::parse(&source, name)?;
        let file = Rc::new(ParsedFile {
            name: name.to_string(),
            source,
            tree,
        });
        self.files.insert(name.to_string(), file.clone());
        Ok(file)
    }

    /// Runs `.gn`, the arguments and the default toolchain's
    /// `BUILDCONFIG.gn`, then every `BUILD.gn` the root one reaches.
    pub fn run(&mut self) -> Result<(), Error> {
        let dotfile = self.file("//.gn")?;
        let scope = Scope::new(Some(self.toolchains[BOOTSTRAP].pre.clone()));
        self.exec_file(&dotfile, "//", BOOTSTRAP, &scope)?;
        self.dotfile = scope.members();
        if let Some(Value::Scope(defaults, _)) = self.dotfile.get("default_args") {
            for (name, value) in defaults.iter() {
                self.args.insert(name.clone(), value.clone());
            }
        }
        let args = match self.settings.args.clone() {
            Some(args) => Some(args),
            None => {
                let path = self.system_path(&format!("{}args.gn", self.settings.build_dir));
                if self.host.exists(&path) {
                    Some(self.host.read(&path).map_err(Error::new)?)
                } else {
                    None
                }
            }
        };
        if let Some(args) = args {
            let name = format!("{}args.gn", self.settings.build_dir);
            let tree = syntax::parse(&args, &name)?;
            let file = Rc::new(ParsedFile {
                name: name.clone(),
                source: args,
                tree,
            });
            // Kept with the files read, as what it compares names platforms
            // too, even where running it fails.
            self.files.insert(name, file.clone());
            let scope = Scope::new(Some(self.toolchains[BOOTSTRAP].pre.clone()));
            let ran = self.exec_file(&file, &self.settings.build_dir.clone(), BOOTSTRAP, &scope);
            // What it set before any failure is kept, as the platform it
            // configures is reported either way.
            for (name, value) in scope.members() {
                self.args.insert(name, value);
            }
            ran?;
        }
        let default = self.new_toolchain(String::new(), HashMap::new())?;
        if self.default_toolchain.is_empty() {
            return Err(Error::new(
                "BUILDCONFIG.gn did not call set_default_toolchain()",
            ));
        }
        let label = self.default_toolchain.clone();
        self.toolchains[default].label = label.clone();
        self.by_label.insert(label.clone(), default);
        let base = self.toolchains[default].base.clone().expect("base");
        base.set("current_toolchain", Value::str(&label));
        base.set("default_toolchain", Value::str(&label));
        self.adopt_default_toolchain(&label);
        // The file defining the default toolchain gives its compile commands,
        // whether or not a dependency reaches its directory.
        let defining = Label::parse(&label, "//", "").map_err(Error::new)?;
        // It and the root of the build are essential however they are
        // first reached: a config BUILDCONFIG.gn defines may already have
        // asked for the root's directory (Devin on #263).
        self.essential.insert((defining.dir.clone(), label.clone()));
        self.queue
            .push_back((defining.dir, label.clone(), format!("toolchain {label}")));
        let root = match self.dotfile.get("root") {
            Some(Value::Str(root)) => {
                let root = Label::parse(root, "//", &label).map_err(Error::new)?;
                root.dir
            }
            _ => "//".to_string(),
        };
        self.essential.insert((root.clone(), label.clone()));
        self.queue
            .push_back((root, label, "the root of the build".into()));
        while let Some((dir, toolchain, referrer)) = self.queue.pop_front() {
            let index = self.toolchain_index(&toolchain, &referrer)?;
            if !self.loaded.insert((dir.clone(), index)) {
                continue;
            }
            let essential = self.essential.contains(&(dir.clone(), toolchain));
            self.load_build_file(&dir, index, &referrer, essential)?;
        }
        self.leave_out_missing();
        Ok(())
    }

    /// Whether `label` is in a directory whose `BUILD.gn` is not there,
    /// for its toolchain.
    pub(crate) fn is_missing(&self, label: &Label) -> bool {
        let toolchain = if label.toolchain.is_empty() {
            &self.default_toolchain
        } else {
            &label.toolchain
        };
        self.missing
            .contains(&(label.dir.clone(), toolchain.clone()))
    }

    /// Takes what the targets and configs name in directories whose
    /// `BUILD.gn` is not there out of their dependencies and configs.
    fn leave_out_missing(&mut self) {
        if self.missing.is_empty() {
            return;
        }
        let default = self.default_toolchain.clone();
        let missing = &self.missing;
        let there = |l: &Label| {
            let toolchain = if l.toolchain.is_empty() {
                &default
            } else {
                &l.toolchain
            };
            !missing.contains(&(l.dir.clone(), toolchain.clone()))
        };
        for def in self.configs.values_mut() {
            def.configs.retain(&there);
        }
        for def in self.targets.values_mut() {
            for labels in [
                &mut def.deps,
                &mut def.public_deps,
                &mut def.data_deps,
                &mut def.gen_deps,
                &mut def.validations,
                &mut def.configs,
                &mut def.public_configs,
                &mut def.all_dependent_configs,
            ] {
                labels.retain(&there);
            }
        }
    }

    /// Gives what the default toolchain's `BUILDCONFIG.gn` defined, before its
    /// label was known, that label.
    fn adopt_default_toolchain(&mut self, label: &str) {
        let fix = |l: &mut Label| {
            if l.toolchain.is_empty() {
                l.toolchain = label.to_string();
            }
        };
        let configs = std::mem::take(&mut self.configs);
        for (key, mut def) in configs {
            def.configs.iter_mut().for_each(fix);
            let key = match Label::parse(&key, "//", "") {
                Ok(mut l) if !key.contains('(') => {
                    fix(&mut l);
                    l.to_string()
                }
                _ => key,
            };
            self.configs.insert(key, def);
        }
    }

    /// Marks `label` as needed by the build, and, once it is defined, asks
    /// for the files of what it depends on, which are needed in turn. As
    /// in GN, a target only another toolchain defines and nothing reaches
    /// loads nothing.
    pub(crate) fn want(&mut self, label: &Label) {
        let mut stack = vec![label.clone()];
        while let Some(l) = stack.pop() {
            let key = l.to_string();
            if self.wanted.insert(key.clone())
                && let Some(journal) = self.journals.last_mut()
            {
                journal.wanted.push(key.clone());
            }
            if !self.targets.contains_key(&key) {
                continue;
            }
            if !self.expanded.insert(key.clone()) {
                continue;
            }
            if let Some(journal) = self.journals.last_mut() {
                journal.expanded.push(key.clone());
            }
            let def = &self.targets[&key];
            let targets: Vec<Label> = def
                .deps
                .iter()
                .chain(&def.public_deps)
                .chain(&def.data_deps)
                .chain(&def.gen_deps)
                .chain(&def.validations)
                .cloned()
                .collect();
            let configs: Vec<Label> = def
                .configs
                .iter()
                .chain(&def.public_configs)
                .chain(&def.all_dependent_configs)
                .cloned()
                .collect();
            for c in &configs {
                self.request(c, &l);
            }
            for t in targets {
                self.request(&t, &l);
                if !self.expanded.contains(&t.to_string()) {
                    stack.push(t);
                }
            }
        }
    }

    /// Whether the build needs target `key`.
    pub(crate) fn is_wanted(&self, key: &str) -> bool {
        self.wanted.contains(key)
    }

    /// Asks for the `BUILD.gn` of `label`'s directory in its toolchain.
    pub fn request(&mut self, label: &Label, referrer: &Label) {
        let toolchain = if label.toolchain.is_empty() {
            self.default_toolchain.clone()
        } else {
            label.toolchain.clone()
        };
        if let Some(&index) = self.by_label.get(&toolchain)
            && self.loaded.contains(&(label.dir.clone(), index))
        {
            return;
        }
        // Defined already, outside its directory's BUILD.gn (by BUILDCONFIG.gn).
        let mut full = label.clone();
        full.toolchain = toolchain.clone();
        let key = full.to_string();
        if self.configs.contains_key(&key) || self.targets.contains_key(&key) {
            return;
        }
        self.queue
            .push_back((label.dir.clone(), toolchain, referrer.to_string()));
    }

    /// The index of the toolchain labelled `label`, set up on first use.
    fn toolchain_index(&mut self, label: &str, referrer: &str) -> Result<usize, Error> {
        if let Some(&index) = self.by_label.get(label) {
            return Ok(index);
        }
        let parsed = Label::parse(label, "//", "").map_err(Error::new)?;
        let key = parsed.without_toolchain();
        if !self.toolchain_defs.contains_key(&key) {
            let default = self.by_label[&self.default_toolchain];
            if self.loaded.insert((parsed.dir.clone(), default)) {
                self.load_build_file(&parsed.dir, default, referrer, true)?;
            }
        }
        let def = self.toolchain_defs.get(&key).cloned().ok_or_else(|| {
            Error::new(format!(
                "{referrer} uses toolchain {label}, which {}BUILD.gn does not define",
                parsed.dir
            ))
        })?;
        let mut overrides = self.args.clone();
        for (name, value) in def.args {
            overrides.insert(name, value);
        }
        let index = self.new_toolchain(key.clone(), overrides)?;
        self.by_label.insert(key, index);
        Ok(index)
    }

    /// Sets up a toolchain: its built-in variables, then `BUILDCONFIG.gn`.
    /// The default toolchain (`label` empty) gets the build arguments as its
    /// overrides; another gets `overrides`.
    fn new_toolchain(
        &mut self,
        label: String,
        overrides: HashMap<Rc<str>, Value>,
    ) -> Result<usize, Error> {
        let is_default = label.is_empty();
        let overrides = if is_default {
            self.args.clone()
        } else {
            overrides
        };
        let build_dir = paths::label_dir(&self.settings.build_dir).to_string();
        let out_dir = if is_default {
            build_dir.clone()
        } else {
            let name = label.rsplit(':').next().unwrap_or("");
            format!("{build_dir}/{name}")
        };
        let pre = Scope::new(None);
        let builtin = |name: &str, default: Value| {
            let value = overrides.get(name).cloned().unwrap_or(default);
            pre.set(name, value);
        };
        builtin("host_os", Value::str(&self.settings.host_os));
        builtin("host_cpu", Value::str(&self.settings.host_cpu));
        builtin("target_os", Value::str(""));
        builtin("target_cpu", Value::str(""));
        builtin("current_os", Value::str(""));
        builtin("current_cpu", Value::str(""));
        pre.set("current_toolchain", Value::str(&label));
        pre.set("default_toolchain", Value::str(&self.default_toolchain));
        pre.set("root_build_dir", Value::str(&build_dir));
        pre.set("root_out_dir", Value::str(&out_dir));
        pre.set("root_gen_dir", Value::str(&format!("{out_dir}/gen")));
        pre.set("python_path", Value::str("python3"));
        pre.set("gn_version", Value::Int(2200));
        let index = self.toolchains.len();
        self.toolchains.push(ToolchainState {
            label,
            overrides,
            pre: pre.clone(),
            base: None,
            imports: HashMap::new(),
            out_dir,
        });
        let buildconfig = match self.dotfile.get("buildconfig") {
            Some(Value::Str(path)) => paths::resolve("//", path),
            _ => return Err(Error::new("//.gn sets no buildconfig")),
        };
        let file = self.file(&buildconfig)?;
        let base = pre.child();
        let dir = paths::dir_of(&buildconfig).to_string();
        let ran = self.exec_file(&file, &dir, index, &base);
        // Kept even when the file stops partway, for what it had set by then
        // (the platform it configures, which an evaluation reports either way).
        self.toolchains[index].base = Some(base);
        ran?;
        Ok(index)
    }

    /// Runs the `BUILD.gn` of directory `dir` in toolchain `index`.
    ///
    /// An `essential` file (the root of the build, or one defining a
    /// toolchain) is never left out for another platform: without it the
    /// platform would have nothing, so its error is the platform's.
    fn load_build_file(
        &mut self,
        dir: &str,
        index: usize,
        referrer: &str,
        essential: bool,
    ) -> Result<(), Error> {
        let mut name = format!("{dir}BUILD.gn");
        if !self.host.exists(&self.system_path(&name)) {
            let secondary = match self.dotfile.get("secondary_source") {
                Some(Value::Str(s)) => Some(format!(
                    "{}{}BUILD.gn",
                    paths::resolve_dir("//", s),
                    dir.trim_start_matches('/')
                )),
                _ => None,
            };
            match secondary {
                Some(s) if self.host.exists(&self.system_path(&s)) => name = s,
                // For another platform, a checkout may lack its own
                // directories (an SDK, a library only it builds).
                _ if self.settings.elsewhere && !essential => {
                    self.unknown.borrow_mut().insert(format!(
                        "{referrer} needs {name}, which is not there: going on without what it defines"
                    ));
                    let toolchain = self.toolchains[index].label.clone();
                    self.missing.insert((dir.to_string(), toolchain));
                    return Ok(());
                }
                _ => {
                    return Err(Error::new(format!(
                        "{referrer} needs {name}, which is not there"
                    )));
                }
            }
        }
        let file = self.file(&name)?;
        let base = self.toolchains[index].base.clone().expect("set up");
        let scope = base.child();
        self.left_out = None;
        if self.settings.elsewhere {
            self.journals.push(crate::journal::Journal {
                queue: self.queue.len(),
                ..Default::default()
            });
        }
        let ran = self.exec_file(&file, dir, index, &scope);
        let journal = if self.settings.elsewhere {
            self.journals.pop()
        } else {
            None
        };
        // For another platform, a file it imports may be in a directory
        // the checkout lacks (the Fuchsia SDK's templates), or the
        // directory may assert it is not built for it (SwiftShader's on
        // s390x): it is then left out as a missing one is.
        match (ran, self.left_out.take()) {
            (Err(_), Some(why)) if !essential => {
                if let Some(journal) = journal {
                    self.take_back(journal);
                }
                self.unknown.borrow_mut().insert(format!(
                    "{referrer} needs {name}, which {why}: going on without what it defines"
                ));
                let toolchain = self.toolchains[index].label.clone();
                self.missing.insert((dir.to_string(), toolchain));
                Ok(())
            }
            (ran, _) => {
                if let (Some(journal), Some(outer)) = (journal, self.journals.last_mut()) {
                    outer.absorb(journal);
                }
                ran
            }
        }
    }

    /// Takes back what a left-out `BUILD.gn` added (see [`Journal`]).
    ///
    /// [`Journal`]: crate::journal::Journal
    fn take_back(&mut self, journal: crate::journal::Journal) {
        for key in &journal.targets {
            self.targets.remove(key);
        }
        for key in &journal.configs {
            self.configs.remove(key);
        }
        for key in &journal.toolchains {
            self.toolchain_defs.remove(key);
        }
        for key in &journal.wanted {
            self.wanted.remove(key);
        }
        for key in &journal.expanded {
            self.expanded.remove(key);
        }
        self.queue.truncate(journal.queue);
    }

    /// The record of the `BUILD.gn` running for another platform, if one is.
    pub(crate) fn journal(&mut self) -> Option<&mut crate::journal::Journal> {
        self.journals.last_mut()
    }

    /// Runs a whole file in `scope`.
    pub fn exec_file(
        &mut self,
        file: &Rc<ParsedFile>,
        dir: &str,
        toolchain: usize,
        scope: &Scope,
    ) -> Result<(), Error> {
        let frame = Frame {
            file: file.clone(),
            dir: Rc::from(dir),
            toolchain,
        };
        let body = file.tree.body().expect("a file node");
        self.exec_statements(&frame, scope, body)
    }

    /// The scope an import of `name` leaves, run once per toolchain.
    pub fn import(&mut self, name: &str, toolchain: usize) -> Result<Scope, Error> {
        let has_base = self.toolchains[toolchain].base.is_some();
        let key = (name.to_string(), has_base);
        if let Some(scope) = self.toolchains[toolchain].imports.get(&key) {
            return Ok(scope.clone());
        }
        let state = &self.toolchains[toolchain];
        let parent = state.base.clone().unwrap_or_else(|| state.pre.clone());
        if self.settings.elsewhere && !self.host.exists(&self.system_path(name)) {
            self.left_out = Some(format!("imports {name}, which is not there"));
            return Err(Error::new(format!("{name} is not there")));
        }
        let file = self.file(name)?;
        let scope = parent.child();
        self.exec_file(&file, paths::dir_of(name), toolchain, &scope)?;
        self.toolchains[toolchain]
            .imports
            .insert(key, scope.clone());
        Ok(scope)
    }
}
