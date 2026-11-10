//! What the readers' tests share: frames written as hex, read with every
//! reader, and looked into by protocol and field name.

use crate::{DissectorTable, uncovered};
use uast_core::{AttributeValue, NodeId, Tree, WireNode};

pub(crate) fn bytes(hex: &str) -> Vec<u8> {
    let digits: String = hex.split_whitespace().collect();
    (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).expect("hex"))
        .collect()
}

/// Reads a frame as `protocol` with every reader, and checks the tree holds.
pub(crate) fn read(protocol: &str, hex: &str) -> (Tree, Vec<u8>) {
    let frame = bytes(hex);
    let tree = DissectorTable::standard()
        .dissect(&protocol.parse().expect("a grammar"), &frame)
        .expect("reads");
    tree.check().expect("well-formed");
    assert_eq!(
        uncovered(&tree, frame.len() as u64),
        vec![],
        "every byte is placed"
    );
    (tree, frame)
}

pub(crate) fn text<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t str> {
    tree.node(id)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

/// The languages of the units and payloads, outermost first.
pub(crate) fn stack(tree: &Tree) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| {
            matches!(
                WireNode::from_type(tree.node(id).node_type),
                Some(WireNode::Unit | WireNode::Payload)
            )
        })
        .map(|id| {
            let language = text(tree, id, "language")
                .unwrap_or("?")
                .trim_start_matches("code:");
            match text(tree, id, "reason") {
                Some(reason) => format!("{language}({reason})"),
                None => language.to_string(),
            }
        })
        .collect()
}

/// A field's value, found by name within the unit of `protocol`.
pub(crate) fn value(tree: &Tree, protocol: &str, name: &str) -> AttributeValue {
    let unit = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| {
            WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Unit)
                && text(tree, id, "language") == Some(&format!("code:{protocol}"))
        })
        .unwrap_or_else(|| panic!("no {protocol} unit"));
    let mut ids = vec![unit];
    while let Some(id) = ids.pop() {
        let node = tree.node(id);
        if WireNode::from_type(node.node_type) == Some(WireNode::Field)
            && text(tree, id, "name") == Some(name)
        {
            return node.attribute("value").cloned().expect("a value");
        }
        // Stay inside this unit: nested units have their own fields.
        for &child in node.children.iter().rev() {
            if id == unit || WireNode::from_type(tree.node(child).node_type) != Some(WireNode::Unit)
            {
                ids.push(child);
            }
        }
    }
    panic!("no {name} in {protocol}")
}

pub(crate) fn int(value: i64) -> AttributeValue {
    AttributeValue::Integer(value)
}

pub(crate) fn txt(value: &str) -> AttributeValue {
    AttributeValue::Text(value.to_string())
}

/// The units written in `protocol`, outermost first.
pub(crate) fn units(tree: &Tree, protocol: &str) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| {
            WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Unit)
                && text(tree, id, "language") == Some(&format!("code:{protocol}"))
        })
        .collect()
}

/// A fact the outermost unit of `protocol` states about itself.
pub(crate) fn fact(tree: &Tree, protocol: &str, key: &str) -> Option<AttributeValue> {
    let unit = *units(tree, protocol).first()?;
    tree.node(unit).attribute(key).cloned()
}

/// The kinds of the options listed by the outermost unit of `protocol`.
pub(crate) fn option_kinds(tree: &Tree, protocol: &str) -> Vec<i64> {
    let unit = units(tree, protocol)[0];
    let Some(&list) =
        tree.node(unit).children.iter().find(|&&child| {
            WireNode::from_type(tree.node(child).node_type) == Some(WireNode::Options)
        })
    else {
        return Vec::new();
    };
    tree.node(list)
        .children
        .iter()
        .filter_map(|&option| match tree.node(option).attribute("kind")? {
            AttributeValue::Integer(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

/// Bytes of a text-protocol unit that no token, field or payload holds, or
/// that two of them hold: the leaves must tile the message exactly.
pub(crate) fn uncovered_text(tree: &Tree, len: u64) -> Vec<std::ops::Range<u64>> {
    let mut leaves: Vec<(u64, u64)> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).children.is_empty())
        .map(|id| {
            let span = tree.node(id).span;
            (span.start, span.end)
        })
        .filter(|(start, end)| start < end)
        .collect();
    leaves.sort();
    let mut gaps = Vec::new();
    let mut at = 0;
    for (start, end) in leaves {
        if start != at {
            // A gap, or bytes two leaves both hold.
            gaps.push(at.min(start)..at.max(start));
        }
        at = at.max(end);
    }
    if at < len {
        gaps.push(at..len);
    }
    gaps
}

/// Every field named `name` anywhere in the tree, in order.
pub(crate) fn field_values(tree: &Tree, name: &str) -> Vec<AttributeValue> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| {
            WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Field)
                && text(tree, id, "name") == Some(name)
        })
        .filter_map(|id| tree.node(id).attribute("value").cloned())
        .collect()
}

/// The name and language of every message, in order.
pub(crate) fn message_names(tree: &Tree) -> Vec<(String, String)> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Message))
        .map(|id| {
            (
                text(tree, id, "name").unwrap_or_default().to_string(),
                text(tree, id, "language").unwrap_or_default().to_string(),
            )
        })
        .collect()
}

/// The reasons of every payload, in order.
pub(crate) fn payload_reasons(tree: &Tree) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Payload))
        .filter_map(|id| text(tree, id, "reason").map(str::to_string))
        .collect()
}

/// Pairs of names and languages, as [`message_names`] lists them.
pub(crate) fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(name, language)| (name.to_string(), language.to_string()))
        .collect()
}
