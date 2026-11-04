//! A safetensors container, read into the parts the format declares.

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeId, NodeType, SafetensorsNode, Span, TreeBuilder, Uast};

use uast_core::TreeError;

use crate::{SafetensorsError, SafetensorsTensor};

/// A safetensors container, read into the parts the format declares.
///
/// The file is a 64-bit little-endian header length, the header itself, and a
/// payload the header's descriptors address. The payload is never read: what a
/// tree holds is the header, and a checkpoint is hundreds of gigabytes of
/// numbers nobody wants in a tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetensorsFile {
    /// The byte length the file writes before its header.
    pub header_bytes: u64,
    /// The offset the payload begins at, which is `8 + header_bytes`.
    pub data_offset: u64,
    /// The `__metadata__` entries, in the order the header holds them.
    pub metadata: Vec<(String, String)>,
    /// The tensor descriptors, in the order the header holds them.
    pub tensors: Vec<SafetensorsTensor>,
}

impl SafetensorsFile {
    /// The tensor declared under `name`, when the header holds it.
    pub fn tensor(&self, name: &str) -> Option<&SafetensorsTensor> {
        self.tensors.iter().find(|tensor| tensor.name == name)
    }

    /// The text recorded under `key` in the header's metadata map.
    pub fn metadata_value(&self, key: &str) -> Option<&str> {
        self.metadata
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The bytes the payload occupies, from the widest tensor end.
    pub fn payload_bytes(&self) -> u64 {
        self.tensors
            .iter()
            .map(|tensor| tensor.end)
            .max()
            .unwrap_or(self.data_offset)
            .saturating_sub(self.data_offset)
    }
}

impl From<TreeError> for SafetensorsError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

/// A container number as an attribute.
fn integer(value: u64) -> Result<i64, SafetensorsError> {
    i64::try_from(value).map_err(|_| SafetensorsError::Unrepresentable(value))
}

impl SafetensorsFile {
    /// The container as a spine tree, under a root that names the dialect.
    ///
    /// Every node carries an empty span, because a binary container is not text
    /// and has no source offsets for the tree to index. Where a tensor's data
    /// sits is in its `begin` and `end` attributes, which are file offsets, so a
    /// reader holding the file can slice the payload without the parser.
    pub fn to_uast(&self) -> Result<Uast, SafetensorsError> {
        let mut builder = TreeBuilder::new();

        let header = builder.push_leaf(
            SafetensorsNode::Header.node_type(),
            Span::EMPTY,
            vec![
                (
                    "header_bytes".to_string(),
                    AttributeValue::Integer(integer(self.header_bytes)?),
                ),
                (
                    "data_offset".to_string(),
                    AttributeValue::Integer(integer(self.data_offset)?),
                ),
                (
                    "tensors".to_string(),
                    AttributeValue::Integer(integer(self.tensors.len() as u64)?),
                ),
            ],
        )?;

        let mut children = vec![header];
        for (key, value) in &self.metadata {
            children.push(builder.push_leaf(
                SafetensorsNode::Metadata.node_type(),
                Span::EMPTY,
                vec![
                    ("key".to_string(), AttributeValue::Text(key.clone())),
                    ("value".to_string(), AttributeValue::Text(value.clone())),
                ],
            )?);
        }
        for tensor in &self.tensors {
            children.push(self.tensor_node(&mut builder, tensor)?);
        }

        let checkpoint = builder.push(
            SafetensorsNode::Checkpoint.node_type(),
            Span::EMPTY,
            vec![(
                "data_offset".to_string(),
                AttributeValue::Integer(integer(self.data_offset)?),
            )],
            &children,
        )?;
        // A container is not text and has no language, so the root says so and
        // the dialect is the body's node type, which is what a dialect id is.
        let root = builder.push(
            NodeType::ROOT,
            Span::EMPTY,
            vec![(
                "language".to_string(),
                AttributeValue::Text("und".to_string()),
            )],
            &[checkpoint],
        )?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(SafetensorsError::Tree)
    }

    /// One tensor node: its name, dtype, shape and byte range.
    fn tensor_node(
        &self,
        builder: &mut TreeBuilder,
        tensor: &SafetensorsTensor,
    ) -> Result<NodeId, SafetensorsError> {
        let mut shape = Vec::new();
        for dimension in &tensor.shape {
            shape.push(builder.push_leaf(
                NodeType::TOKEN,
                Span::EMPTY,
                vec![
                    (
                        "kind".to_string(),
                        AttributeValue::Text("number".to_string()),
                    ),
                    (
                        "text".to_string(),
                        AttributeValue::Text(dimension.to_string()),
                    ),
                ],
            )?);
        }

        Ok(builder.push(
            SafetensorsNode::Tensor.node_type(),
            Span::EMPTY,
            vec![
                (
                    "name".to_string(),
                    AttributeValue::Text(tensor.name.clone()),
                ),
                // The dtype's name, not a code: `F8_E4M3` is what the header says
                // and what a reader needs.
                (
                    "dtype".to_string(),
                    AttributeValue::Text(tensor.dtype.name().to_string()),
                ),
                (
                    "begin".to_string(),
                    AttributeValue::Integer(integer(tensor.begin)?),
                ),
                (
                    "end".to_string(),
                    AttributeValue::Integer(integer(tensor.end)?),
                ),
                (
                    "bytes".to_string(),
                    AttributeValue::Integer(integer(tensor.bytes())?),
                ),
            ],
            &shape,
        )?)
    }
}
