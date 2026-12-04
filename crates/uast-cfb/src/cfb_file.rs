use std::collections::HashMap;
use std::path::PathBuf;
use uast_core::{AttributeValue, CfbNode, NodeId, NodeType, Span, TreeBuilder, TreeError, Uast};

use crate::CfbEntry;

/// A compound file and the physical allocation tables needed to interpret it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfbFile {
    /// Original file, including padding and unallocated bytes.
    pub bytes: Vec<u8>,
    /// Sector size in bytes.
    pub sector_size: usize,
    /// Sector IDs occupied by the FAT.
    pub fat_sectors: Vec<u32>,
    /// FAT entries in sector order.
    pub fat: Vec<u32>,
    /// Mini-FAT entries in chain order.
    pub mini_fat: Vec<u32>,
    /// Root storage, nested storages, and streams in traversal order.
    pub entries: Vec<CfbEntry>,
}

impl CfbFile {
    /// Looks up a stream by its absolute path.
    pub fn stream(&self, path: impl AsRef<std::path::Path>) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|entry| entry.path == path.as_ref())?
            .contents
            .as_deref()
    }

    /// A lossless binary dialect tree. Binary content is hex-encoded in
    /// attributes; `source` retains even bytes not belonging to a live stream.
    pub fn to_uast(&self) -> Result<Uast, TreeError> {
        let mut builder = TreeBuilder::new();
        let header = builder.push_leaf(
            CfbNode::Header.node_type(),
            Span::EMPTY,
            vec![
                (
                    "sector_size".into(),
                    AttributeValue::Integer(self.sector_size as i64),
                ),
                ("source".into(), AttributeValue::Text(hex(&self.bytes))),
            ],
        )?;
        let mut children: HashMap<PathBuf, Vec<NodeId>> = HashMap::new();
        for entry in self.entries.iter().rev() {
            let mut attributes = vec![
                (
                    "path".into(),
                    AttributeValue::Text(entry.path.to_string_lossy().into_owned()),
                ),
                ("clsid".into(), AttributeValue::Text(entry.clsid.clone())),
                (
                    "state_bits".into(),
                    AttributeValue::Integer(i64::from(entry.state_bits)),
                ),
            ];
            let node_kind = if let Some(contents) = &entry.contents {
                attributes.push(("contents".into(), AttributeValue::Text(hex(contents))));
                CfbNode::Stream.node_type()
            } else {
                CfbNode::Storage.node_type()
            };
            let mut descendants = children.remove(&entry.path).unwrap_or_default();
            descendants.reverse();
            let node = builder.push(node_kind, Span::EMPTY, attributes, &descendants)?;
            if let Some(parent) = entry.path.parent() {
                children.entry(parent.to_path_buf()).or_default().push(node);
            } else {
                children.entry(PathBuf::new()).or_default().push(node);
            }
        }
        let mut body = vec![header];
        for (name, values) in [
            ("fat_sectors", &self.fat_sectors),
            ("fat", &self.fat),
            ("mini_fat", &self.mini_fat),
        ] {
            body.push(builder.push_leaf(
                CfbNode::AllocationTable.node_type(),
                Span::EMPTY,
                vec![
                        ("name".into(), AttributeValue::Text(name.into())),
                        (
                            "entries".into(),
                            AttributeValue::Text(
                                values
                                    .iter()
                                    .map(u32::to_string)
                                    .collect::<Vec<_>>()
                                    .join(","),
                            ),
                        ),
                    ],
            )?);
        }
        if let Some(roots) = children.remove(&PathBuf::new()) {
            body.extend(roots);
        }
        let file = builder.push(CfbNode::File.node_type(), Span::EMPTY, Vec::new(), &body)?;
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[file])?;
        Ok(Uast::Tree(builder.finish(root)?))
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        result.push(DIGITS[(byte >> 4) as usize] as char);
        result.push(DIGITS[(byte & 15) as usize] as char);
    }
    result
}
