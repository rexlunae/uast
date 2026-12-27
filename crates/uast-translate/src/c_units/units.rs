use crate::c_units::command::{forced_includes, invocation_in, normalize};
use crate::c_units::host::{Host, read_paths, root_relative};
use crate::c_units::probe::{Probe, build_path, probe_command, probe_may_run};
use crate::c_units::unit_language::UnitLanguage;
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use uast_build::{BuildGraph, BuildSystem, Target};
use uast_core::{NullProgress, ProgressPhase, ProgressSink, Tree};
use uast_mozilla::Session;
use uast_preprocessor::{CFamilyLanguage, Config, Preprocessed};
use uast_rustgen::CConstant;

/// Preprocessor trees by file and language, with the bytes they were read
/// from.
pub(crate) type Trees = HashMap<(PathBuf, CFamilyLanguage), (Rc<[u8]>, Rc<Tree>)>;

/// The translation units of a build, preprocessed when asked for.
pub struct Units {
    root: PathBuf,
    graph: Arc<BuildGraph>,
    /// The targets in the selection that compile each source, by label.
    owners: HashMap<String, Vec<String>>,
    probes: HashMap<(String, UnitLanguage), Probe>,
    /// Every file a unit read, under any of its targets, relative to the
    /// root.
    read: BTreeSet<String>,
    /// Each file's preprocessor tree, with the bytes it was read from, so
    /// the headers units share are read once per run.
    trees: Trees,
    /// The conditions decided without a header the tree does not have, by
    /// what they asked about (a macro, or a header), with the units that
    /// asked it.
    decided_without: BTreeMap<(String, bool), BTreeSet<String>>,
    /// Whether a constant macro is kept as its name.
    expand_constants: bool,
    /// Where progress goes.
    sink: Arc<dyn ProgressSink>,
    /// The Mozilla configuration gaps already reported.
    said_gaps: BTreeSet<Session>,
}

/// The selected targets and every target they depend on.
fn closure_labels(graph: &BuildGraph) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut pending: Vec<String> = if graph.default_targets.is_empty() {
        graph.targets.keys().cloned().collect()
    } else {
        graph.default_targets.clone()
    };
    while let Some(label) = pending.pop() {
        if !seen.insert(label.clone()) {
            continue;
        }
        if let Some(target) = graph.targets.get(&label) {
            pending.extend(
                target
                    .public_deps
                    .iter()
                    .chain(&target.deps)
                    .chain(&target.gen_deps)
                    .chain(&target.validations)
                    .chain(&target.data_deps)
                    .cloned(),
            );
        }
    }
    seen
}

impl Units {
    /// The translation units of `graph` under `root`, reporting no progress.
    pub fn new(root: &Path, graph: Arc<BuildGraph>) -> Self {
        let sink: Arc<dyn ProgressSink> = Arc::new(NullProgress);
        Self::with_sink(root, graph, sink)
    }

    /// The translation units of `graph` under `root`, reporting progress to
    /// `sink`.
    pub fn with_sink(root: &Path, graph: Arc<BuildGraph>, sink: Arc<dyn ProgressSink>) -> Self {
        let mut owners: HashMap<String, Vec<String>> = HashMap::new();
        for label in closure_labels(&graph) {
            let Some(target) = graph.targets.get(&label) else {
                continue;
            };
            if !target.kind.compiles() {
                continue;
            }
            for source in &target.sources {
                owners
                    .entry(source.clone())
                    .or_default()
                    .push(label.clone());
            }
        }
        Units {
            root: root.to_path_buf(),
            graph,
            owners,
            probes: HashMap::new(),
            read: BTreeSet::new(),
            trees: HashMap::new(),
            decided_without: BTreeMap::new(),
            expand_constants: false,
            sink,
            said_gaps: BTreeSet::new(),
        }
    }

    /// Every file the units preprocessed so far read, relative to the root.
    pub fn read(&self) -> &BTreeSet<String> {
        &self.read
    }

    /// The conditions the units preprocessed so far decided without a
    /// header the tree does not have.
    pub fn decided_without(&self) -> &BTreeMap<(String, bool), BTreeSet<String>> {
        &self.decided_without
    }

    /// Notes the conditions `unit`, preprocessed from `path`, decided
    /// without a header the tree does not have.
    fn note_decided_without(&mut self, path: &str, unit: &Preprocessed) {
        for condition in &unit.decided_without {
            self.decided_without
                .entry((condition.name.clone(), condition.header))
                .or_default()
                .insert(path.to_string());
        }
    }

    /// The build directory, absolute.
    fn build_dir(&self) -> PathBuf {
        self.root.join(&self.graph.build_dir)
    }

    /// A path the compiler or the build gives as the preprocessor reads it:
    /// relative to the root when it is inside the tree.
    fn build_path(&self, path: &str) -> PathBuf {
        build_path(&self.build_dir(), &self.root, path)
    }

    /// Where the header `header`, forced into every unit by `-include`, is.
    fn forced_path(&self, header: &str, source: &str, config: &Config) -> Option<PathBuf> {
        let path = Path::new(header);
        if path.is_absolute() {
            return None;
        }
        let from_build = self.build_path(header);
        let mut candidates = vec![from_build, self.root.join(path)];
        if let Some(dir) = Path::new(source).parent() {
            candidates.push(normalize(&dir.join(path)));
        }
        for dir in config
            .include_dirs
            .iter()
            .chain(&config.quote_dirs)
            .chain(&config.system_dirs)
        {
            candidates.push(normalize(&dir.join(path)));
        }
        candidates
            .into_iter()
            .find(|candidate| self.root.join(candidate).is_file())
    }

    /// [`Units::preprocess`] with constant macros written out as their
    /// values rather than kept as their names.
    pub fn preprocess_expanded(&mut self, path: &str) -> Result<Preprocessed> {
        self.expand_constants = true;
        let result = self.preprocess(path);
        self.expand_constants = false;
        result
    }

    /// Preprocesses `path` (relative to the root) as its targets compile
    /// it.
    pub fn preprocess(&mut self, path: &str) -> Result<Preprocessed> {
        let sink = self.sink.clone();
        let _task = sink.task_start(ProgressPhase::Translate, &format!("preprocess {path}"));
        let labels = self
            .owners
            .get(path)
            .with_context(|| format!("{path}: no target of the build compiles it"))?
            .clone();
        let first = self.preprocess_as(path, &labels[0])?;
        read_paths(&self.root, &first, &mut self.read);
        self.note_decided_without(path, &first);
        for label in &labels[1..] {
            let other = self.preprocess_as(path, label)?;
            read_paths(&self.root, &other, &mut self.read);
            self.note_decided_without(path, &other);
            let values = |unit: &Preprocessed| -> Vec<(String, String)> {
                unit.kept
                    .iter()
                    .map(|c| (c.name.clone(), c.value.clone()))
                    .collect()
            };
            ensure!(
                other.text == first.text && values(&other) == values(&first),
                "{path}: {} and {label} compile it differently (their defines, include \
                 directories or flags give different code), and translating both versions \
                 of one source is not supported yet",
                labels[0]
            );
        }
        Ok(first)
    }

    /// The instruction set the build assembles `path` for, as its first
    /// target's compiler defines it (`__x86_64__` and the like); `None`
    /// when the build names no compiler (C and C++ only; assembly with no
    /// assembler is refused) or the processor is one this tool does not
    /// know.
    pub fn instruction_set(&mut self, path: &str) -> Result<Option<&'static str>> {
        let label = self
            .owners
            .get(path)
            .and_then(|labels| labels.first())
            .with_context(|| format!("{path}: no target of the build compiles it"))?
            .clone();
        let language = UnitLanguage::of(path);
        let key = (label.clone(), language);
        if !self.probes.contains_key(&key) {
            let graph = self.graph.clone();
            let probe = self.probe(&label, &graph.targets[&label], language)?;
            self.probes.insert(key.clone(), probe);
        }
        let probe = &self.probes[&key];
        let defines = match probe.command {
            Some(_) => &probe.defines,
            None => &self.graph.targets[&label].defines,
        };
        let defined = |name: &str| defines.iter().any(|d| d.split('=').next() == Some(name));
        Ok([
            ("__x86_64__", "x86-64"),
            ("__i386__", "x86"),
            ("__aarch64__", "aarch64"),
            ("__arm__", "arm"),
            ("__riscv", "riscv64"),
        ]
        .into_iter()
        .find(|(name, _)| defined(name))
        .map(|(_, isa)| isa))
    }

    /// The constants the tree's headers and sources define that `unit` kept
    /// by name ([`Preprocessed::kept`]), with their values.
    pub fn constants(&self, unit: &Preprocessed) -> Vec<CConstant> {
        unit.kept
            .iter()
            .filter(|c| root_relative(&self.root, &unit.files[c.file as usize].0).is_some())
            .map(|c| CConstant {
                name: c.name.clone(),
                value: c.value.clone(),
            })
            .collect()
    }

    /// Preprocesses `path` as the target `label` compiles it.
    fn preprocess_as(&mut self, path: &str, label: &str) -> Result<Preprocessed> {
        let graph = self.graph.clone();
        let target = &graph.targets[label];
        let language = UnitLanguage::of(path);
        let key = (label.to_string(), language);
        if !self.probes.contains_key(&key) {
            if self.graph.system == BuildSystem::Mozilla {
                let directory = label
                    .strip_prefix("//")
                    .and_then(|label| label.split_once(':'))
                    .map(|(directory, _)| directory)
                    .unwrap_or_default();
                let toolchain = graph.toolchains.get(&target.toolchain);
                let compiled = toolchain
                    .and_then(|tools| match language {
                        UnitLanguage::Cpp => tools.cxx.as_deref(),
                        UnitLanguage::C => tools.c.as_deref(),
                        UnitLanguage::Assembly => tools.asm.as_deref(),
                    })
                    .is_some();
                let mut gaps = BTreeSet::from([Session::ConfigHeader]);
                if !compiled {
                    gaps.insert(Session::Compiler);
                }
                if flags_for(target, language).is_empty() {
                    gaps.insert(Session::Flags);
                }
                for session in gaps {
                    if self.said_gaps.insert(session) {
                        self.sink.warn(&format!(
                            "{directory} is described by a backend.mk that gives {}, which the \
                             export in {} holds: what the units there are compiled with is what \
                             their fragment says alone, and the code translated may not be what \
                             the compiler sees",
                            session.label(),
                            graph.build_dir
                        ));
                    }
                }
            }
            let probe = self.probe(label, target, language)?;
            self.probes.insert(key.clone(), probe);
        }
        let probe = &self.probes[&key];
        let mut config = Config {
            cplusplus: language == UnitLanguage::Cpp,
            assembler: language == UnitLanguage::Assembly,
            ..Config::default()
        };
        match probe.command {
            Some(_) => config.defines.extend(probe.defines.iter().cloned()),
            None => config.defines.extend(target.defines.iter().cloned()),
        }
        let sysroots = sysroots_of(&graph.build_dir, target);
        let own = |dirs: &mut dyn Iterator<Item = PathBuf>| -> Vec<PathBuf> {
            dirs.filter(|dir| {
                dir.is_relative() && !sysroots.iter().any(|root| dir.starts_with(root))
            })
            .collect()
        };
        config.include_dirs = own(&mut target.include_dirs.iter().map(PathBuf::from));
        config.quote_dirs = own(&mut probe.quote_dirs.iter().cloned());
        config.system_dirs = own(&mut probe.system_dirs.iter().cloned());
        config.keep_missing_includes = true;
        config.standard_headers = language == UnitLanguage::Cpp;
        if language == UnitLanguage::Cpp {
            config.cxx_library = uast_preprocessor::CxxLibrary::Models;
        }
        config.keep_constants = !self.expand_constants;
        config.includes = probe
            .unfound
            .iter()
            .filter_map(|header| self.forced_path(header, path, &config))
            .collect();
        let mut host = Host {
            root: &self.root,
            probe: self.probes.get_mut(&key).unwrap(),
            trees: &mut self.trees,
        };
        uast_preprocessor::preprocess(Path::new(path), &config, &mut host)
            .map_err(|e| anyhow::anyhow!("{e}"))
            .with_context(|| format!("preprocess {path} as {label} compiles it"))
    }

    /// Asks the toolchain's compiler, run under the target's flags, for its
    /// predefined macros and search directories.
    fn probe(&self, label: &str, target: &Target, language: UnitLanguage) -> Result<Probe> {
        let toolchain = self.graph.toolchains.get(&target.toolchain);
        let tool = toolchain.and_then(|t| match language {
            UnitLanguage::Cpp => t.cxx.as_deref(),
            UnitLanguage::C => t.c.as_deref(),
            UnitLanguage::Assembly => t.asm.as_deref(),
        });
        let Some(command) = tool else {
            ensure!(
                language != UnitLanguage::Assembly,
                "{label}: the build names no assembler for toolchain {}, so what its \
                 assembly holds for the build's processor cannot be known",
                target.toolchain
            );
            return Ok(Probe::default());
        };
        let (compiler, flags) = invocation_in(command, target, language, Some(&self.root))
            .with_context(|| format!("{label}: the toolchain's command `{command}`"))?;
        let language = language.compiler_name();
        let compiler_path = if compiler.contains('/') {
            self.build_dir().join(&compiler)
        } else {
            PathBuf::from(&compiler)
        };
        probe_may_run(&compiler_path, &self.root)
            .with_context(|| format!("{label}: the toolchain's compiler `{compiler}`"))?;
        let probed = probe_command(&compiler_path, &flags, language, &self.build_dir())?;
        let output = probed.output;
        let forced = forced_includes(&flags);
        let unfound = probed.dropped;
        let validated = probed.flags;
        let mut probe = Probe::default();
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Some(rest) = line.strip_prefix("#define ") {
                let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
                probe.defines.push(format!("{name}={value}"));
            }
        }
        let mut list: Option<bool> = None;
        for line in String::from_utf8_lossy(&output.stderr).lines() {
            if line.starts_with("#include \"...\" search starts here") {
                list = Some(true);
            } else if line.starts_with("#include <...> search starts here") {
                list = Some(false);
            } else if line.starts_with("End of search list") {
                list = None;
            } else if let Some(quote) = list {
                let dir = line.trim().trim_end_matches(" (framework directory)");
                let dir = self.build_path(dir);
                if quote {
                    probe.quote_dirs.push(dir);
                } else {
                    probe.system_dirs.push(dir);
                }
            }
        }
        probe.command = Some((
            compiler_path,
            validated,
            language.to_string(),
            self.build_dir(),
        ));
        probe.forced = forced;
        probe.unfound = unfound;
        Ok(probe)
    }
}

/// The flags the build gives a source of `language`.
fn flags_for(target: &Target, language: UnitLanguage) -> Vec<String> {
    let mut flags = match language {
        UnitLanguage::Assembly => target.asmflags.clone(),
        _ => target.cflags.clone(),
    };
    match language {
        UnitLanguage::C => flags.extend(target.cflags_c.iter().cloned()),
        UnitLanguage::Cpp => flags.extend(target.cflags_cc.iter().cloned()),
        UnitLanguage::Assembly => {}
    }
    flags
}

/// The system roots `target` compiles against, relative to the root.
fn sysroots_of(build_dir: &str, target: &Target) -> BTreeSet<String> {
    let mut roots = BTreeSet::new();
    let flags = target
        .cflags
        .iter()
        .chain(&target.cflags_c)
        .chain(&target.cflags_cc);
    let mut flags = flags.map(String::as_str).peekable();
    while let Some(flag) = flags.next() {
        let dir = if let Some(dir) = flag.strip_prefix("--sysroot=") {
            Some(dir)
        } else if flag == "--sysroot" || flag == "-isysroot" {
            flags.next()
        } else {
            flag.strip_prefix("-isysroot")
        };
        if let Some(dir) = dir.filter(|d| !d.is_empty())
            && let Some(dir) = from_build_dir(build_dir, dir)
        {
            roots.insert(dir);
        }
    }
    roots
}

/// `path`, given relative to the build directory `build_dir` (itself
/// relative to the root), relative to the root; `None` when it is absolute
/// or leads out of the tree.
fn from_build_dir(build_dir: &str, path: &str) -> Option<String> {
    if path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = build_dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}
