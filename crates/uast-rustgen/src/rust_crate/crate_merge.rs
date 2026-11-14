use super::{
    CargoFeature, CfgPredicate, Crate, FileContent, FileContentRead, ItemKey, MergedFile, ReadFile,
    Syntax, Target, TargetOs, Variant,
};
use crate::failure::Result;
use crate::{bail, ensure};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// One crate from the translations of a program for several platforms.
/// Each platform's crate is added in turn; an item every platform writes
/// the same way is kept once, as it is, and one written differently, or
/// only for some, is kept in each of its forms under `#[cfg(...)]` naming
/// the platforms that write it so. The crate then builds on every platform
/// the program was translated for, each with its own code.
///
/// A crate that cannot be merged is refused whole: the merge is as it was
/// before it was offered.
#[derive(Debug)]
pub struct CrateMerge {
    targets: Vec<Target>,
    added: BTreeSet<usize>,
    name: Option<String>,
    files: Vec<(String, MergedFile)>,
}

impl CrateMerge {
    /// A merge of the crates for `targets`, each named by its index here.
    pub fn new(targets: Vec<Target>) -> Result<Self> {
        let distinct: BTreeSet<&Target> = targets.iter().collect();
        ensure!(
            distinct.len() == targets.len(),
            "two of the platforms merged are the same Rust target, which `cfg` cannot tell apart"
        );
        ensure!(!targets.is_empty(), "no platforms to merge");
        // Features are additive: Cargo can turn on two at once (as
        // `--all-features` does), and then two platforms' code would be in
        // one build. One feature to a system keeps the selections apart.
        let mut features: BTreeMap<&TargetOs, &CargoFeature> = BTreeMap::new();
        for target in &targets {
            if let Some(feature) = &target.feature
                && let Some(other) = features.insert(&target.os, feature)
            {
                ensure!(
                    other == feature,
                    "the platforms of target_os {} are told apart by two features ({other} and                      {feature}), which Cargo can turn on together; one system takes one feature",
                    target.os
                );
            }
        }
        Ok(Self {
            targets,
            added: BTreeSet::new(),
            name: None,
            files: vec![],
        })
    }

    /// Adds the crate translated for `self.targets[target]`. Everything is
    /// checked before anything is kept, so a refused crate leaves the merge
    /// as it was, and can be offered again once fixed.
    pub fn add(&mut self, target: usize, krate: Crate) -> Result<()> {
        ensure!(target < self.targets.len(), "no platform {target} to merge");
        let platform = &self.targets[target];
        ensure!(
            !self.added.contains(&target),
            "the crate for {platform} was added twice"
        );
        if let Some(name) = &self.name {
            ensure!(
                *name == krate.name,
                "the platforms' crates are named differently ({name} and {})",
                krate.name
            );
        }
        let first = self.added.is_empty();
        let paths: BTreeSet<&str> = krate.files.iter().map(|(p, _)| p.as_str()).collect();
        let known: BTreeSet<&str> = self.files.iter().map(|(p, _)| p.as_str()).collect();
        if !first && paths != known {
            let differ: Vec<&str> = paths.symmetric_difference(&known).copied().collect();
            bail!(
                "the crate for {platform} has other files than the platforms before it: {}",
                differ.join(", ")
            );
        }
        // Every file is read and checked against the merge first.
        let mut read = vec![];
        for (path, content) in krate.files {
            let merged = self.files.iter().find(|(p, _)| *p == path).map(|(_, m)| m);
            let content = match (merged, content) {
                (None | Some(MergedFile::Text(_)), FileContent::Text(text)) => {
                    FileContentRead::Text(text)
                }
                (None, FileContent::Rust(file)) => {
                    FileContentRead::Rust(ReadFile::read(&path, file)?)
                }
                (Some(MergedFile::Rust { inner, .. }), FileContent::Rust(file)) => {
                    let file = ReadFile::read(&path, file)?;
                    ensure!(
                        *inner == file.inner,
                        "{path} has other inner attributes for {platform} than for the \
                         platforms before it; `cfg` cannot tell them apart"
                    );
                    FileContentRead::Rust(file)
                }
                _ => bail!("{path} is Rust for some platforms and not for others"),
            };
            read.push((path, content));
        }
        // Nothing can fail from here on.
        self.added.insert(target);
        self.name.get_or_insert(krate.name);
        for (path, content) in read {
            let index = match self.files.iter().position(|(p, _)| *p == path) {
                Some(index) => index,
                None => {
                    let empty = match &content {
                        FileContentRead::Rust(file) => MergedFile::Rust {
                            inner: file.inner.clone(),
                            first: None,
                            next: HashMap::new(),
                            items: HashMap::new(),
                            tails: vec![],
                        },
                        FileContentRead::Text(_) => MergedFile::Text(vec![]),
                    };
                    self.files.push((path, empty));
                    self.files.len() - 1
                }
            };
            match (&mut self.files[index].1, content) {
                (MergedFile::Text(variants), FileContentRead::Text(text)) => {
                    match variants.iter_mut().find(|(t, _)| *t == text) {
                        Some((_, targets)) => {
                            targets.insert(target);
                        }
                        None => variants.push((text, BTreeSet::from([target]))),
                    }
                }
                (
                    MergedFile::Rust {
                        first,
                        next,
                        items,
                        tails,
                        ..
                    },
                    FileContentRead::Rust(mut file),
                ) => {
                    for comment in std::mem::take(&mut file.tail) {
                        if !tails.contains(&comment) {
                            tails.push(comment);
                        }
                    }
                    merge_items(target, file, first, next, items)
                }
                _ => unreachable!("checked above"),
            }
        }
        Ok(())
    }

    /// The merged crate. Every platform must have been added.
    pub fn finish(self) -> Result<Crate> {
        let missing: Vec<String> = (0..self.targets.len())
            .filter(|i| !self.added.contains(i))
            .map(|i| self.targets[i].to_string())
            .collect();
        ensure!(
            missing.is_empty(),
            "no crate was added for {}",
            missing.join(", ")
        );
        let all: BTreeSet<usize> = (0..self.targets.len()).collect();
        let features: BTreeSet<&CargoFeature> = self
            .targets
            .iter()
            .filter_map(|t| t.feature.as_ref())
            .collect();
        let mut files = vec![];
        for (path, merged) in self.files {
            let content = match merged {
                MergedFile::Text(mut variants) => {
                    let manifest = path == "Cargo.toml" || path.ends_with("/Cargo.toml");
                    if manifest && (variants.len() > 1 || !features.is_empty()) {
                        // What one platform's manifest needs (a dependency
                        // only its code uses) does no harm on the others.
                        FileContent::Text(merge_manifests(
                            &path,
                            variants.iter().map(|(text, _)| text.as_str()),
                            &features,
                        )?)
                    } else if variants.len() == 1 {
                        FileContent::Text(variants.remove(0).0)
                    } else {
                        bail!("{path} differs between the platforms and is not Rust");
                    }
                }
                MergedFile::Rust {
                    inner,
                    first,
                    mut next,
                    mut items,
                    tails,
                } => {
                    let mut children = inner;
                    let mut at = first;
                    while let Some(key) = at {
                        at = next.remove(&key);
                        let variants = items.remove(&key).unwrap_or_default();
                        if let [only] = variants.as_slice()
                            && only.targets == all
                        {
                            children.extend(only.group.iter().cloned());
                            continue;
                        }
                        for variant in variants {
                            children.push(predicate(&self.targets, &variant.targets).attribute());
                            children.extend(variant.group);
                        }
                    }
                    children.extend(tails);
                    FileContent::Rust(Syntax::node("source_file", children))
                }
            };
            files.push((path, content));
        }
        Ok(Crate {
            name: self.name.unwrap_or_default(),
            files,
        })
    }
}

/// Adds one platform's items to a merged file: each as a new way of
/// writing an item it already has, or as a new item placed after the one
/// before it on this platform, so the merged order agrees with each
/// platform's.
fn merge_items(
    target: usize,
    file: ReadFile,
    first: &mut Option<ItemKey>,
    next: &mut HashMap<ItemKey, ItemKey>,
    items: &mut HashMap<ItemKey, Vec<Variant>>,
) {
    let mut previous: Option<ItemKey> = None;
    for (key, group) in file.items {
        match items.get_mut(&key) {
            Some(variants) => match variants.iter_mut().find(|v| v.group == group) {
                Some(variant) => {
                    variant.targets.insert(target);
                }
                None => variants.push(Variant {
                    group,
                    targets: BTreeSet::from([target]),
                }),
            },
            None => {
                // Linked in after the item before it here, or first.
                match &previous {
                    Some(before) => {
                        if let Some(after) = next.insert(before.clone(), key.clone()) {
                            next.insert(key.clone(), after);
                        }
                    }
                    None => {
                        if let Some(old) = first.replace(key.clone()) {
                            next.insert(key.clone(), old);
                        }
                    }
                }
                items.insert(
                    key.clone(),
                    vec![Variant {
                        group,
                        targets: BTreeSet::from([target]),
                    }],
                );
            }
        }
        previous = Some(key);
    }
}

/// The predicate that holds on exactly the platforms `chosen` of `targets`:
/// grouped by system, or by processor, whichever names fewer.
fn predicate(targets: &[Target], chosen: &BTreeSet<usize>) -> CfgPredicate {
    let system = |t: &Target| {
        let label = match &t.feature {
            Some(feature) => format!("{}+{feature}", t.os),
            None => t.os.to_string(),
        };
        (label, system_term(targets, t))
    };
    let processor = |t: &Target| {
        (
            t.arch.to_string(),
            CfgPredicate::Pair {
                key: "target_arch",
                value: t.arch.to_string(),
            },
        )
    };
    type Axis<'a> = &'a dyn Fn(&Target) -> (String, CfgPredicate);
    let by = |outer: Axis, inner: Axis| {
        let mut groups: BTreeMap<String, (CfgPredicate, BTreeMap<String, CfgPredicate>)> =
            BTreeMap::new();
        for &i in chosen {
            let (label, term) = outer(&targets[i]);
            let (inner_label, inner_term) = inner(&targets[i]);
            groups
                .entry(label)
                .or_insert_with(|| (term, BTreeMap::new()))
                .1
                .insert(inner_label, inner_term);
        }
        let mut size = 0;
        let terms = groups
            .into_iter()
            .map(|(group, (term, inners))| {
                let everywhere = targets
                    .iter()
                    .filter(|t| outer(t).0 == group)
                    .all(|t| inners.contains_key(&inner(t).0));
                size += term.pairs();
                if everywhere {
                    term
                } else {
                    size += inners.values().map(CfgPredicate::pairs).sum::<usize>();
                    CfgPredicate::all(vec![
                        term,
                        CfgPredicate::any(inners.into_values().collect()),
                    ])
                }
            })
            .collect();
        (size, CfgPredicate::any(terms))
    };
    let (system_size, by_system) = by(&system, &processor);
    let (arch_size, by_arch) = by(&processor, &system);
    if arch_size < system_size {
        by_arch
    } else {
        by_system
    }
}

/// What holds on the system of `target`: its `target_os`, and its feature
/// if it has one; with none, that none of the features the platforms of
/// its `target_os` are told apart by is on.
fn system_term(targets: &[Target], target: &Target) -> CfgPredicate {
    let os = CfgPredicate::Pair {
        key: "target_os",
        value: target.os.to_string(),
    };
    let feature = |f: &CargoFeature| CfgPredicate::Pair {
        key: "feature",
        value: f.to_string(),
    };
    if let Some(own) = &target.feature {
        return CfgPredicate::all(vec![os, feature(own)]);
    }
    let others: BTreeSet<&CargoFeature> = targets
        .iter()
        .filter(|t| t.os == target.os)
        .filter_map(|t| t.feature.as_ref())
        .collect();
    if others.is_empty() {
        return os;
    }
    CfgPredicate::all(vec![
        os,
        CfgPredicate::Not(Box::new(CfgPredicate::any(
            others.into_iter().map(feature).collect(),
        ))),
    ])
}

/// The manifests, merged table by table: every key any of them sets, with
/// the value they agree on. Two that give one key different values cannot
/// both hold, and are refused. A package's manifest also declares the
/// `features` that select platforms, so `cfg(feature = ...)` names one.
fn merge_manifests<'a>(
    path: &str,
    texts: impl Iterator<Item = &'a str>,
    features: &BTreeSet<&CargoFeature>,
) -> Result<String> {
    let mut merged = toml::Table::new();
    for text in texts {
        let table: toml::Table = text
            .parse()
            .map_err(|e| crate::Error::Lowering(format!("{path} is not TOML: {e}")))?;
        merge_table(path, "", &mut merged, table)?;
    }
    if merged.contains_key("package") && !features.is_empty() {
        let declared = merged
            .entry("features")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        let toml::Value::Table(declared) = declared else {
            bail!("{path}: `features` is not a table");
        };
        for feature in features {
            declared
                .entry(feature.as_str())
                .or_insert_with(|| toml::Value::Array(vec![]));
        }
    }
    toml::to_string(&merged).map_err(|e| crate::Error::Lowering(format!("write {path}: {e}")))
}

fn merge_table(path: &str, at: &str, into: &mut toml::Table, from: toml::Table) -> Result<()> {
    for (key, value) in from {
        let place = if at.is_empty() {
            key.clone()
        } else {
            format!("{at}.{key}")
        };
        match (into.get_mut(&key), value) {
            (None, value) => {
                into.insert(key, value);
            }
            (Some(toml::Value::Table(existing)), toml::Value::Table(table)) => {
                merge_table(path, &place, existing, table)?;
            }
            (Some(existing), value) => ensure!(
                *existing == value,
                "{path}: the platforms set {place} differently ({existing} and {value})"
            ),
        }
    }
    Ok(())
}
