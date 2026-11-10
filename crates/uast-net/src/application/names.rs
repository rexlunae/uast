use crate::{FieldValue, NetError, UnitWriter};
use std::collections::HashMap;
use uast_core::NodeId;

/// The domain names of one DNS-shaped message, read as RFC 1035 §4.1.4 lays
/// them out: labels, each a length and its bytes, ending in an empty label or
/// a compression pointer to a name written earlier in the message.
///
/// Every label read is remembered by its offset, so a pointer becomes a
/// field whose `target` is a reference to the label node it points at.
#[derive(Default)]
pub(crate) struct Names {
    labels: HashMap<usize, (NodeId, String)>,
    netbios: bool,
    /// Where the message begins in the unit: pointers count from there, and
    /// over TCP a length comes first.
    base: usize,
}

impl Names {
    /// Names whose labels are NetBIOS names in RFC 1001's first-level
    /// encoding: thirty-two letters, each the high or low half of a byte plus
    /// `A`. A label that decodes is spelled as the name and its suffix byte,
    /// `WORKGROUP<1d>`.
    pub(crate) fn netbios() -> Self {
        Self {
            netbios: true,
            ..Self::default()
        }
    }

    /// The same names, in a message that begins `base` bytes into its unit.
    pub(crate) fn from(mut self, base: usize) -> Self {
        self.base = base;
        self
    }

    /// The name at `at`, as a field holding its labels (and pointer); returns
    /// the field, the name as dotted text, and where the bytes after it begin.
    pub(crate) fn read(
        &mut self,
        unit: &mut UnitWriter<'_>,
        field_name: &str,
        at: usize,
    ) -> Result<(NodeId, String, usize), NetError> {
        let mut parts = Vec::new();
        let mut text: Vec<String> = Vec::new();
        let mut cursor = at;
        let mut fresh = Vec::new();
        let end = loop {
            let length = unit.u8(cursor)?;
            match length >> 6 {
                0 if length == 0 => {
                    let root = unit.make_field("root", cursor..cursor + 1, 0u8)?;
                    parts.push(root);
                    // A pointer may reach the root alone: the name `.`.
                    self.labels.entry(cursor).or_insert((root, String::new()));
                    break cursor + 1;
                }
                0 => {
                    let label_end = cursor + 1 + usize::from(length);
                    let raw = unit.slice(cursor + 1..label_end)?;
                    let label = self
                        .netbios
                        .then(|| decode_netbios(raw))
                        .flatten()
                        .unwrap_or_else(|| String::from_utf8_lossy(raw).into_owned());
                    let node = unit.make_field("label", cursor..label_end, label.as_str())?;
                    parts.push(node);
                    fresh.push((cursor, node, text.len()));
                    text.push(label);
                    cursor = label_end;
                }
                3 => {
                    let target = usize::from(unit.u16(cursor)? & 0x3FFF);
                    let (node, rest) = self.labels.get(&(self.base + target)).cloned().ok_or_else(
                        || {
                            NetError::Malformed(format!(
                                "compression pointer at {cursor} to {target}, where no label begins"
                            ))
                        },
                    )?;
                    let pointer = unit.node(
                        uast_core::WireNode::Field,
                        cursor..cursor + 2,
                        vec![
                            ("name", FieldValue::Text("pointer".to_string())),
                            ("value", FieldValue::Unsigned(target as u64)),
                            ("target", FieldValue::Reference(node)),
                        ],
                        &[],
                    )?;
                    parts.push(pointer);
                    if !rest.is_empty() {
                        text.push(rest);
                    }
                    break cursor + 2;
                }
                _ => {
                    return Err(NetError::Malformed(format!(
                        "label type {length:#04x} at {cursor}"
                    )));
                }
            }
            if text.len() > 127 {
                return Err(NetError::Malformed(format!(
                    "name at {at} has over 127 labels"
                )));
            }
        };
        // Each label read here begins a name a later pointer may reach.
        for (offset, node, index) in fresh {
            let rest = text[index..].join(".");
            self.labels.insert(offset, (node, rest));
        }
        let dotted = if text.is_empty() {
            ".".to_string()
        } else {
            text.join(".")
        };
        let field = unit.node(
            uast_core::WireNode::Field,
            at..end,
            vec![
                ("name", FieldValue::Text(field_name.to_string())),
                ("value", FieldValue::Text(dotted.clone())),
            ],
            &parts,
        )?;
        Ok((field, dotted, end))
    }
}

/// A first-level-encoded NetBIOS name: sixteen bytes, the last a suffix.
fn decode_netbios(label: &[u8]) -> Option<String> {
    if label.len() != 32 || !label.iter().all(|byte| (b'A'..=b'P').contains(byte)) {
        return None;
    }
    let bytes: Vec<u8> = label
        .chunks(2)
        .map(|pair| ((pair[0] - b'A') << 4) | (pair[1] - b'A'))
        .collect();
    let name = String::from_utf8_lossy(&bytes[..15]).trim_end().to_string();
    Some(format!("{name}<{:02x}>", bytes[15]))
}
