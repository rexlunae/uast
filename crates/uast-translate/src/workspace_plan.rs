use crate::WorkspaceCrate;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use uast_build::{BuildGraph, TargetKind};

/// The Cargo crates a build's target graph condenses into.
///
/// Mutually dependent targets are condensed by Tarjan's strongly connected
/// components algorithm, so no emitted `Cargo.toml` can name a crate cycle.
/// Internal helper targets are folded into the top-level crate that consumes
/// them, and library and executable packages become workspace members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePlan {
    /// The crates the workspace emits, in deterministic name order.
    pub crates: Vec<WorkspaceCrate>,
    /// The crate each build target compiles into, by target label.
    pub target_crates: BTreeMap<String, String>,
    /// The crate each source file belongs to, by normalized source path.
    pub source_crates: BTreeMap<PathBuf, String>,
}

impl WorkspacePlan {
    /// The workspace plan for every target in `graph`.
    pub fn from_build_graph(graph: &BuildGraph) -> Self {
        let active: BTreeSet<String> = graph.targets.keys().cloned().collect();
        Self::plan(graph, &active)
    }

    /// The workspace plan for the targets in `selected` (which is the selected
    /// targets and their dependency closure).
    pub(crate) fn from_build_graph_selected(
        graph: &BuildGraph,
        selected: &BTreeSet<String>,
    ) -> Self {
        Self::plan(graph, selected)
    }

    /// A plan with one crate named `package`, for a tree translated without a
    /// build graph.
    pub fn single(package: impl Into<String>) -> Self {
        let name = package.into();
        Self {
            crates: vec![WorkspaceCrate {
                name,
                targets: Vec::new(),
                sources: Vec::new(),
                dependencies: Vec::new(),
                binary: false,
            }],
            target_crates: BTreeMap::new(),
            source_crates: BTreeMap::new(),
        }
    }

    /// The crate `path` belongs to, when the plan names it.
    pub fn crate_for_source(&self, path: &Path) -> Option<&str> {
        let key = normalize_source(path);
        self.source_crates.get(&key).map(String::as_str)
    }

    /// Gives a single planned crate `name`, keeping its mappings consistent.
    pub fn set_single_crate_name(&mut self, name: impl Into<String>) {
        if self.crates.len() != 1 {
            return;
        }
        let name = name.into();
        let old = std::mem::replace(&mut self.crates[0].name, name.clone());
        for value in self.target_crates.values_mut() {
            if *value == old {
                *value = name.clone();
            }
        }
        for value in self.source_crates.values_mut() {
            if *value == old {
                *value = name.clone();
            }
        }
    }

    /// Keeps only the planned crates that own at least one of `paths`,
    /// dropping dependencies on the dropped crates.
    pub fn retain_crates_with_sources(&mut self, paths: &[PathBuf]) {
        if self.crates.len() <= 1 || self.source_crates.is_empty() {
            return;
        }
        let active: BTreeSet<String> = paths
            .iter()
            .filter_map(|path| self.source_crates.get(&normalize_source(path)).cloned())
            .collect();
        if active.is_empty() {
            return;
        }
        let names: BTreeSet<String> = self
            .crates
            .iter()
            .filter(|krate| active.contains(&krate.name))
            .map(|krate| krate.name.clone())
            .collect();
        if names.is_empty() {
            return;
        }
        self.crates.retain(|krate| names.contains(&krate.name));
        for krate in &mut self.crates {
            krate.dependencies.retain(|dep| names.contains(dep));
        }
        self.target_crates.retain(|_, name| names.contains(name));
        self.source_crates.retain(|_, name| names.contains(name));
    }

    fn plan(graph: &BuildGraph, active: &BTreeSet<String>) -> Self {
        let labels: Vec<String> = active
            .iter()
            .filter(|label| graph.targets.contains_key(*label))
            .cloned()
            .collect();
        let index_of: BTreeMap<&str, usize> = labels
            .iter()
            .enumerate()
            .map(|(index, label)| (label.as_str(), index))
            .collect();
        let edges: Vec<Vec<usize>> = labels
            .iter()
            .map(|label| {
                let target = &graph.targets[label];
                let mut out = BTreeSet::new();
                for dep in target
                    .public_deps
                    .iter()
                    .chain(&target.deps)
                    .chain(&target.gen_deps)
                    .chain(&target.data_deps)
                    .chain(&target.validations)
                {
                    if let Some(&index) = index_of.get(dep.as_str()) {
                        out.insert(index);
                    }
                }
                out.into_iter().collect()
            })
            .collect();
        let code_edges: Vec<Vec<usize>> = labels
            .iter()
            .map(|label| {
                let target = &graph.targets[label];
                let mut out = BTreeSet::new();
                for dep in target
                    .public_deps
                    .iter()
                    .chain(&target.deps)
                    .chain(&target.gen_deps)
                {
                    if let Some(&index) = index_of.get(dep.as_str()) {
                        out.insert(index);
                    }
                }
                out.into_iter().collect()
            })
            .collect();
        let components = strongly_connected(&edges);
        let component_of = component_index(&components, labels.len());
        let count = components.len();
        let compilable: Vec<bool> = components
            .iter()
            .map(|component| {
                component.iter().any(|&node| {
                    graph
                        .targets
                        .get(&labels[node])
                        .is_some_and(|target| target.kind.compiles())
                })
            })
            .collect();
        let mut incoming = vec![false; count];
        let mut incoming_code = vec![false; count];
        for (from, component) in components.iter().enumerate() {
            if !compilable[from] {
                continue;
            }
            for &node in component {
                for &next in &edges[node] {
                    let to = component_of[next];
                    if to != from && compilable[to] {
                        incoming[to] = true;
                    }
                }
                for &next in &code_edges[node] {
                    let to = component_of[next];
                    if to != from && compilable[to] {
                        incoming_code[to] = true;
                    }
                }
            }
        }
        let mut component_edges: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); count];
        for (from, component) in components.iter().enumerate() {
            for &node in component {
                for &next in &edges[node] {
                    let to = component_of[next];
                    if to != from {
                        component_edges[from].insert(to);
                    }
                }
            }
        }
        let mut component_consumers: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); count];
        for (from, targets) in component_edges.iter().enumerate() {
            for &to in targets {
                component_consumers[to].insert(from);
            }
        }
        let is_executable = |component: usize| {
            components[component].iter().any(|&node| {
                graph
                    .targets
                    .get(&labels[node])
                    .is_some_and(|target| matches!(target.kind, TargetKind::Executable))
            })
        };
        // Libraries and executables are roots because they emit a target of
        // their own. A component nothing depends on is a root as well.
        let mut is_root: Vec<bool> = (0..count)
            .map(|component| {
                if !compilable[component] {
                    return false;
                }
                let has_library = components[component].iter().any(|&node| {
                    graph
                        .targets
                        .get(&labels[node])
                        .is_some_and(|target| is_library(target.kind))
                });
                has_library
                    || !incoming[component]
                    || is_executable(component) && !incoming_code[component]
            })
            .collect();
        let mut roots: Vec<usize>;
        let mut roots_reaching: Vec<BTreeSet<usize>>;
        let mut root_reaches: BTreeMap<usize, BTreeSet<usize>>;
        let owner: Vec<Option<usize>>;
        loop {
            roots = (0..count).filter(|&component| is_root[component]).collect();
            roots_reaching = vec![BTreeSet::new(); count];
            root_reaches = BTreeMap::new();
            for &root in &roots {
                let reachable = reachable_from(root, &component_edges);
                for &component in &reachable {
                    roots_reaching[component].insert(root);
                }
                root_reaches.insert(
                    root,
                    reachable
                        .into_iter()
                        .filter(|&component| is_root[component] && component != root)
                        .collect(),
                );
            }
            let mut owners: Vec<Option<usize>> = vec![None; count];
            for component in 0..count {
                if !compilable[component] {
                    continue;
                }
                if is_root[component] {
                    owners[component] = Some(component);
                    continue;
                }
                let candidates = &roots_reaching[component];
                let chosen = candidates.iter().copied().find(|root| {
                    candidates.iter().all(|other| {
                        other == root
                            || !root_reaches
                                .get(root)
                                .is_some_and(|reaches| reaches.contains(other))
                    })
                });
                owners[component] = chosen
                    .or_else(|| candidates.iter().next().copied())
                    .or(Some(component));
            }
            // A non-root component whose compilable consumers end up in more
            // than one crate cannot be folded into any one of them: the other
            // crates would have to import its items from a crate that may not
            // even be a library. Promote it to a library crate of its own.
            let mut promoted = Vec::new();
            for component in 0..count {
                if !compilable[component] || is_root[component] {
                    continue;
                }
                let mut consumer_crates = BTreeSet::new();
                let mut pending: Vec<usize> =
                    component_consumers[component].iter().copied().collect();
                let mut seen = BTreeSet::new();
                while let Some(from) = pending.pop() {
                    if !seen.insert(from) {
                        continue;
                    }
                    if compilable[from] {
                        if let Some(root) = owners[from] {
                            consumer_crates.insert(root);
                        }
                    } else {
                        pending.extend(component_consumers[from].iter().copied());
                    }
                }
                if consumer_crates.len() > 1 {
                    promoted.push(component);
                }
            }
            if promoted.is_empty() {
                owner = owners;
                break;
            }
            for component in promoted {
                is_root[component] = true;
            }
        }
        let mut names: BTreeMap<usize, String> = BTreeMap::new();
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for &root in &roots {
            let mut parts: Vec<String> = components[root]
                .iter()
                .filter_map(|&node| {
                    let target = graph.targets.get(&labels[node])?;
                    (target.kind.compiles() && !matches!(target.kind, TargetKind::SourceSet))
                        .then(|| labels[node].clone())
                })
                .collect();
            if parts.is_empty() {
                parts = components[root]
                    .iter()
                    .filter_map(|&node| {
                        let target = graph.targets.get(&labels[node])?;
                        target.kind.compiles().then(|| labels[node].clone())
                    })
                    .collect();
            }
            parts.sort();
            let mut base = parts
                .iter()
                .map(|label| sanitize_crate_name(label))
                .collect::<Vec<_>>()
                .join("_");
            if base.is_empty() {
                base = "crate".to_string();
            }
            let mut name = base.clone();
            let mut suffix = 2usize;
            while !taken.insert(name.clone()) {
                name = format!("{base}_{suffix}");
                suffix += 1;
            }
            names.insert(root, name);
        }
        Self::assemble(
            graph,
            &labels,
            &code_edges,
            &component_of,
            &compilable,
            &owner,
            &names,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        graph: &BuildGraph,
        labels: &[String],
        code_edges: &[Vec<usize>],
        component_of: &[usize],
        compilable: &[bool],
        owner: &[Option<usize>],
        names: &BTreeMap<usize, String>,
    ) -> Self {
        let mut crates: BTreeMap<String, WorkspaceCrate> = BTreeMap::new();
        for name in names.values() {
            crates.insert(
                name.clone(),
                WorkspaceCrate {
                    name: name.clone(),
                    targets: Vec::new(),
                    sources: Vec::new(),
                    dependencies: Vec::new(),
                    binary: false,
                },
            );
        }
        let mut target_crates = BTreeMap::new();
        let mut source_crates = BTreeMap::new();
        for (node, label) in labels.iter().enumerate() {
            if !compilable[component_of[node]] {
                continue;
            }
            let target = &graph.targets[label];
            let component = component_of[node];
            let root = owner[component].unwrap_or(component);
            let Some(crate_name) = names.get(&root).cloned() else {
                continue;
            };
            target_crates.insert(label.clone(), crate_name.clone());
            let Some(krate) = crates.get_mut(&crate_name) else {
                continue;
            };
            krate.targets.push(label.clone());
            if matches!(target.kind, TargetKind::Executable) {
                krate.binary = true;
            }
            for source in target.sources.iter().chain(&target.public) {
                let path = normalize_source(Path::new(source));
                if !krate.sources.contains(&path) {
                    krate.sources.push(path.clone());
                }
                source_crates
                    .entry(path)
                    .or_insert_with(|| crate_name.clone());
            }
        }
        let binary_crates: BTreeSet<String> = crates
            .values()
            .filter(|krate| krate.binary)
            .map(|krate| krate.name.clone())
            .collect();
        for (node, label) in labels.iter().enumerate() {
            let Some(from_crate) = target_crates.get(label).cloned() else {
                continue;
            };
            let mut stack: Vec<usize> = code_edges[node].clone();
            let mut seen: BTreeSet<usize> = BTreeSet::new();
            let mut dependencies: BTreeSet<String> = BTreeSet::new();
            while let Some(next) = stack.pop() {
                if !seen.insert(next) {
                    continue;
                }
                if let Some(to_crate) = target_crates.get(&labels[next])
                    && to_crate != &from_crate
                    && !binary_crates.contains(to_crate)
                {
                    // Cross-crate references are emitted by their defining
                    // crate's name, so every crate reached through the code
                    // dependency graph must appear in `Cargo.toml`, not only
                    // the first one met on each path. A target reached only
                    // through `data_deps` runs alongside, not with, the
                    // consumer, so it is not a Cargo or runtime dependency.
                    dependencies.insert(to_crate.clone());
                }
                stack.extend(code_edges[next].iter().copied());
            }
            if let Some(krate) = crates.get_mut(&from_crate) {
                for dep in dependencies {
                    if !krate.dependencies.contains(&dep) {
                        krate.dependencies.push(dep);
                    }
                }
            }
        }
        for krate in crates.values_mut() {
            krate.targets.sort();
            krate.sources.sort();
            krate.dependencies.sort();
            krate.dependencies.dedup();
        }
        Self {
            crates: crates.into_values().collect(),
            target_crates,
            source_crates,
        }
    }
}

fn is_library(kind: TargetKind) -> bool {
    matches!(
        kind,
        TargetKind::StaticLibrary
            | TargetKind::SharedLibrary
            | TargetKind::LoadableModule
            | TargetKind::RustLibrary
            | TargetKind::RustProcMacro
    )
}

fn sanitize_crate_name(label: &str) -> String {
    let tail = label
        .rsplit_once(':')
        .map(|(_, name)| name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| label.rsplit('/').next().unwrap_or(label));
    let mut name = String::with_capacity(tail.len());
    for character in tail.chars() {
        if character.is_ascii_alphanumeric() {
            name.push(character.to_ascii_lowercase());
        } else {
            name.push('_');
        }
    }
    if name.is_empty() {
        name.push_str("crate");
    }
    if name
        .chars()
        .next()
        .is_some_and(|character| character.is_ascii_digit())
    {
        name.insert(0, '_');
    }
    name
}

fn normalize_source(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => normalized.push(".."),
            Component::Normal(part) => normalized.push(part),
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Path::new("/")),
        }
    }
    normalized
}

fn reachable_from(root: usize, edges: &[BTreeSet<usize>]) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    seen.insert(root);
    let mut stack = vec![root];
    while let Some(component) = stack.pop() {
        for &next in &edges[component] {
            if seen.insert(next) {
                stack.push(next);
            }
        }
    }
    seen
}

/// Tarjan's strongly connected components, iteratively so deep graphs need no
/// recursion and no built-in depth cap.
fn strongly_connected(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let count = edges.len();
    let mut indices: Vec<Option<usize>> = vec![None; count];
    let mut low = vec![0usize; count];
    let mut on_stack = vec![false; count];
    let mut stack: Vec<usize> = Vec::new();
    let mut next_index = 0usize;
    let mut components: Vec<Vec<usize>> = Vec::new();
    let mut call_stack: Vec<(usize, usize)> = Vec::new();
    for start in 0..count {
        if indices[start].is_some() {
            continue;
        }
        indices[start] = Some(next_index);
        low[start] = next_index;
        next_index += 1;
        stack.push(start);
        on_stack[start] = true;
        call_stack.push((start, 0));
        while let Some(&(node, neighbor)) = call_stack.last() {
            if neighbor < edges[node].len() {
                let next = edges[node][neighbor];
                call_stack.last_mut().unwrap().1 += 1;
                if indices[next].is_none() {
                    indices[next] = Some(next_index);
                    low[next] = next_index;
                    next_index += 1;
                    stack.push(next);
                    on_stack[next] = true;
                    call_stack.push((next, 0));
                } else if on_stack[next] {
                    low[node] = low[node].min(indices[next].unwrap());
                }
            } else {
                call_stack.pop();
                if low[node] == indices[node].unwrap() {
                    let mut component = Vec::new();
                    loop {
                        let top = stack.pop().unwrap();
                        on_stack[top] = false;
                        component.push(top);
                        if top == node {
                            break;
                        }
                    }
                    components.push(component);
                }
                if let Some(&(parent, _)) = call_stack.last() {
                    low[parent] = low[parent].min(low[node]);
                }
            }
        }
    }
    components
}

fn component_index(components: &[Vec<usize>], count: usize) -> Vec<usize> {
    let mut component_of = vec![0usize; count];
    for (index, component) in components.iter().enumerate() {
        for &node in component {
            component_of[node] = index;
        }
    }
    component_of
}
