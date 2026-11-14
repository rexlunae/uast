use super::{CfgPredicate, Crate, FileContent, ItemKey, MergedFile, Syntax, Target, Variant};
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

/// One platform's Rust file, read into its inner attributes and its items,
/// each with the outer attributes before it and what identifies it.
struct ReadFile {
    inner: Vec<Syntax>,
    items: Vec<(ItemKey, Vec<Syntax>)>,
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
                (None, FileContent::Rust(file)) => FileContentRead::Rust(read_file(&path, file)?),
                (Some(MergedFile::Rust { inner, .. }), FileContent::Rust(file)) => {
                    let file = read_file(&path, file)?;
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
                        first, next, items, ..
                    },
                    FileContentRead::Rust(file),
                ) => merge_items(target, file, first, next, items),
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
        let mut files = vec![];
        for (path, merged) in self.files {
            let content = match merged {
                MergedFile::Text(mut variants) => {
                    if variants.len() == 1 {
                        FileContent::Text(variants.remove(0).0)
                    } else if path == "Cargo.toml" || path.ends_with("/Cargo.toml") {
                        // What one platform's manifest needs (a dependency
                        // only its code uses) does no harm on the others.
                        FileContent::Text(merge_manifests(
                            &path,
                            variants.iter().map(|(text, _)| text.as_str()),
                        )?)
                    } else {
                        bail!("{path} differs between the platforms and is not Rust");
                    }
                }
                MergedFile::Rust {
                    inner,
                    first,
                    mut next,
                    mut items,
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

/// A file of an offered crate, read and checked.
enum FileContentRead {
    Rust(ReadFile),
    Text(String),
}

/// One platform's Rust `file`, read into inner attributes and items.
fn read_file(path: &str, file: Syntax) -> Result<ReadFile> {
    ensure!(
        file.kind == "source_file",
        "{path} is not a Rust source file"
    );
    let mut inner = vec![];
    let mut items = vec![];
    let mut pending: Vec<Syntax> = vec![];
    let mut seen: HashMap<ItemKey, usize> = HashMap::new();
    for child in file.children {
        match child.kind.as_str() {
            "inner_attribute_item" if pending.is_empty() && items.is_empty() => inner.push(child),
            // An outer attribute belongs to the item after it.
            "attribute_item" | "line_comment" | "block_comment" => pending.push(child),
            // What a `macro_rules!` defines is seen only by what comes after
            // it in the file, so its place among items is part of what it
            // means; items are merged by what they are, not where they are.
            "macro_definition" | "macro_invocation" => {
                bail!(
                    "{path}: macros are not merged across platforms yet (their place in the file matters)"
                )
            }
            _ => {
                let base = key_of(&child);
                let occurrence = seen.entry(base.clone()).or_insert(0);
                let key = with_occurrence(base, *occurrence);
                *occurrence += 1;
                pending.push(child);
                items.push((key, std::mem::take(&mut pending)));
            }
        }
    }
    // Comments at the end need no item after them, and are kept there;
    // an attribute does.
    ensure!(
        pending.iter().all(|s| s.kind != "attribute_item"),
        "{path} ends with an attribute that belongs to no item"
    );
    if !pending.is_empty() {
        let key = ItemKey::Whole {
            item: pending.clone(),
            occurrence: 0,
        };
        items.push((key, pending));
    }
    Ok(ReadFile { inner, items })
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

/// What identifies `item` among the items of its file, before counting.
fn key_of(item: &Syntax) -> ItemKey {
    let field = |name: &str| item.children.iter().find(|c| c.field == Some(name));
    let named = match item.kind.as_str() {
        "impl_item" => Some(
            [field("trait"), field("type")]
                .into_iter()
                .flatten()
                .map(tokens)
                .collect::<Vec<_>>()
                .join(" for "),
        ),
        _ => field("name").map(tokens),
    };
    match named {
        Some(name) => ItemKey::Named {
            kind: item.kind.clone(),
            name,
            occurrence: 0,
        },
        None => ItemKey::Whole {
            item: vec![item.clone()],
            occurrence: 0,
        },
    }
}

fn with_occurrence(key: ItemKey, n: usize) -> ItemKey {
    match key {
        ItemKey::Named { kind, name, .. } => ItemKey::Named {
            kind,
            name,
            occurrence: n,
        },
        ItemKey::Whole { item, .. } => ItemKey::Whole {
            item,
            occurrence: n,
        },
    }
}

/// The token text under `node`, one space apart.
fn tokens(node: &Syntax) -> String {
    fn walk(node: &Syntax, out: &mut Vec<String>) {
        if let Some(text) = &node.text {
            out.push(text.clone());
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = vec![];
    walk(node, &mut out);
    out.join(" ")
}

/// The predicate that holds on exactly the platforms `chosen` of `targets`:
/// grouped by operating system, or by processor, whichever names fewer.
fn predicate(targets: &[Target], chosen: &BTreeSet<usize>) -> CfgPredicate {
    let by = |outer: fn(&Target) -> &str,
              inner: fn(&Target) -> &str,
              outer_key: &'static str,
              inner_key: &'static str| {
        let mut groups: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for &i in chosen {
            groups
                .entry(outer(&targets[i]))
                .or_default()
                .insert(inner(&targets[i]));
        }
        let mut size = 0;
        let terms = groups
            .into_iter()
            .map(|(group, inners)| {
                let everywhere = targets
                    .iter()
                    .filter(|t| outer(t) == group)
                    .all(|t| inners.contains(inner(t)));
                let pair = CfgPredicate::Pair {
                    key: outer_key,
                    value: group.to_string(),
                };
                size += 1;
                if everywhere {
                    pair
                } else {
                    size += inners.len();
                    CfgPredicate::all(vec![
                        pair,
                        CfgPredicate::any(
                            inners
                                .into_iter()
                                .map(|value| CfgPredicate::Pair {
                                    key: inner_key,
                                    value: value.to_string(),
                                })
                                .collect(),
                        ),
                    ])
                }
            })
            .collect();
        (size, CfgPredicate::any(terms))
    };
    let (os_size, by_os) = by(
        |t| t.os.as_str(),
        |t| t.arch.as_str(),
        "target_os",
        "target_arch",
    );
    let (arch_size, by_arch) = by(
        |t| t.arch.as_str(),
        |t| t.os.as_str(),
        "target_arch",
        "target_os",
    );
    if arch_size < os_size { by_arch } else { by_os }
}

/// The manifests, merged table by table: every key any of them sets, with
/// the value they agree on. Two that give one key different values cannot
/// both hold, and are refused.
fn merge_manifests<'a>(path: &str, texts: impl Iterator<Item = &'a str>) -> Result<String> {
    let mut merged = toml::Table::new();
    for text in texts {
        let table: toml::Table = text
            .parse()
            .map_err(|e| crate::Error::Lowering(format!("{path} is not TOML: {e}")))?;
        merge_table(path, "", &mut merged, table)?;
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
