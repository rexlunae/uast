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
        Ok(Self {
            targets,
            added: BTreeSet::new(),
            name: None,
            files: vec![],
        })
    }

    /// Adds the crate translated for `self.targets[target]`.
    pub fn add(&mut self, target: usize, krate: Crate) -> Result<()> {
        ensure!(target < self.targets.len(), "no platform {target} to merge");
        ensure!(
            self.added.insert(target),
            "the crate for {} was added twice",
            describe(&self.targets[target])
        );
        match &self.name {
            None => self.name = Some(krate.name),
            Some(name) => ensure!(
                *name == krate.name,
                "the platforms' crates are named differently ({name} and {})",
                krate.name
            ),
        }
        let first = self.added.len() == 1;
        let paths: BTreeSet<&str> = krate.files.iter().map(|(p, _)| p.as_str()).collect();
        let known: BTreeSet<&str> = self.files.iter().map(|(p, _)| p.as_str()).collect();
        if !first && paths != known {
            let differ: Vec<&str> = paths.symmetric_difference(&known).copied().collect();
            bail!(
                "the crate for {} has other files than the platforms before it: {}",
                describe(&self.targets[target]),
                differ.join(", ")
            );
        }
        for (path, content) in krate.files {
            let index = match self.files.iter().position(|(p, _)| *p == path) {
                Some(index) => index,
                None => {
                    let empty = match content {
                        FileContent::Rust(_) => MergedFile::Rust {
                            inner: vec![],
                            order: vec![],
                            items: HashMap::new(),
                        },
                        FileContent::Text(_) => MergedFile::Text(vec![]),
                    };
                    self.files.push((path.clone(), empty));
                    self.files.len() - 1
                }
            };
            let merged = &mut self.files[index].1;
            match (merged, content) {
                (MergedFile::Text(variants), FileContent::Text(text)) => {
                    match variants.iter_mut().find(|(t, _)| *t == text) {
                        Some((_, targets)) => {
                            targets.insert(target);
                        }
                        None => variants.push((text, BTreeSet::from([target]))),
                    }
                }
                (
                    MergedFile::Rust {
                        inner,
                        order,
                        items,
                    },
                    FileContent::Rust(file),
                ) => add_items(&path, first, target, file, inner, order, items)?,
                _ => bail!("{path} is Rust for some platforms and not for others"),
            }
        }
        Ok(())
    }

    /// The merged crate. Every platform must have been added.
    pub fn finish(self) -> Result<Crate> {
        let missing: Vec<String> = (0..self.targets.len())
            .filter(|i| !self.added.contains(i))
            .map(|i| describe(&self.targets[i]))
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
                        FileContent::Text(union_of_lines(
                            variants.iter().map(|(text, _)| text.as_str()),
                        ))
                    } else {
                        bail!("{path} differs between the platforms and is not Rust");
                    }
                }
                MergedFile::Rust {
                    inner,
                    order,
                    mut items,
                } => {
                    let mut children = inner;
                    for key in order {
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

/// `os/arch`, for messages.
fn describe(target: &Target) -> String {
    format!("{}/{}", target.os, target.arch)
}

/// Adds the items of one platform's Rust `file` to a merged file.
fn add_items(
    path: &str,
    first: bool,
    target: usize,
    file: Syntax,
    inner: &mut Vec<Syntax>,
    order: &mut Vec<ItemKey>,
    items: &mut HashMap<ItemKey, Vec<Variant>>,
) -> Result<()> {
    ensure!(
        file.kind == "source_file",
        "{path} is not a Rust source file"
    );
    let mut own_inner = vec![];
    let mut pending: Vec<Syntax> = vec![];
    let mut seen: HashMap<ItemKey, usize> = HashMap::new();
    for child in file.children {
        match child.kind.as_str() {
            "inner_attribute_item" if pending.is_empty() => own_inner.push(child),
            // An outer attribute belongs to the item after it.
            "attribute_item" | "line_comment" | "block_comment" => pending.push(child),
            _ => {
                let base = key_of(&child);
                let occurrence = seen.entry(base.clone()).or_insert(0);
                let key = with_occurrence(base, *occurrence);
                *occurrence += 1;
                pending.push(child);
                let group = std::mem::take(&mut pending);
                let variants = items.entry(key.clone()).or_insert_with(|| {
                    order.push(key);
                    vec![]
                });
                match variants.iter_mut().find(|v| v.group == group) {
                    Some(variant) => {
                        variant.targets.insert(target);
                    }
                    None => variants.push(Variant {
                        group,
                        targets: BTreeSet::from([target]),
                    }),
                }
            }
        }
    }
    ensure!(
        pending.is_empty(),
        "{path} ends with an attribute that belongs to no item"
    );
    if first {
        *inner = own_inner;
    } else {
        ensure!(
            *inner == own_inner,
            "{path} has other inner attributes on some platforms; they cannot be told apart by `cfg`"
        );
    }
    Ok(())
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
    let (os_size, by_os) = by(|t| &t.os, |t| &t.arch, "target_os", "target_arch");
    let (arch_size, by_arch) = by(|t| &t.arch, |t| &t.os, "target_arch", "target_os");
    if arch_size < os_size { by_arch } else { by_os }
}

/// Every line of `texts`, each once: the first text's in order, then each
/// line another adds after the line it follows there.
fn union_of_lines<'a>(texts: impl Iterator<Item = &'a str>) -> String {
    let mut lines: Vec<&str> = vec![];
    for text in texts {
        let mut at = 0;
        for line in text.lines() {
            match lines.iter().position(|l| *l == line) {
                Some(found) => at = found + 1,
                None => {
                    lines.insert(at, line);
                    at += 1;
                }
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}
