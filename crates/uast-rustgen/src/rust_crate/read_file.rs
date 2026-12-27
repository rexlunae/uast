use super::{ItemKey, Syntax};
use crate::failure::Result;
use crate::{bail, ensure};
use std::collections::HashMap;

/// One platform's Rust file, read into its inner attributes, its items,
/// each with the outer attributes and comments before it and what
/// identifies it, and the comments after the last item.
pub(super) struct ReadFile {
    pub(super) inner: Vec<Syntax>,
    pub(super) items: Vec<(ItemKey, Vec<Syntax>)>,
    pub(super) tail: Vec<Syntax>,
}

impl ReadFile {
    /// Reads one platform's Rust `file`.
    ///
    /// A top-level macro is refused, even one every platform writes alike:
    /// what a `macro_rules!` defines is seen only by what comes after it in
    /// the file, and an invocation may expand to items, so its place among
    /// the items is part of what it means, while items are merged by what
    /// they are and not where they are. Nothing rustgen lowers writes one
    /// at the top of a file, so the refusal names the case rather than
    /// guessing a place for it.
    pub(super) fn read(path: &str, file: Syntax) -> Result<Self> {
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
                "inner_attribute_item" if pending.is_empty() && items.is_empty() => {
                    inner.push(child)
                }
                // An outer attribute belongs to the item after it.
                "attribute_item" | "line_comment" | "block_comment" => pending.push(child),
                "macro_definition" | "macro_invocation" => {
                    bail!(
                        "{path}: macros are not merged across platforms yet (their place in the file matters)"
                    )
                }
                _ => {
                    let base = key_of(&child);
                    let occurrence = seen.entry(base.clone()).or_insert(0);
                    let key = base.with_occurrence(*occurrence);
                    *occurrence += 1;
                    pending.push(child);
                    items.push((key, std::mem::take(&mut pending)));
                }
            }
        }
        // Comments at the end need no item after them and stay there; an
        // attribute does.
        ensure!(
            pending.iter().all(|s| s.kind != "attribute_item"),
            "{path} ends with an attribute that belongs to no item"
        );
        Ok(Self {
            inner,
            items,
            tail: pending,
        })
    }
}

/// What identifies `item` among the items of its file, before counting.
fn key_of(item: &Syntax) -> ItemKey {
    let field = |name: &str| {
        item.children
            .iter()
            .find(|c| c.field.as_deref() == Some(name))
    };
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
