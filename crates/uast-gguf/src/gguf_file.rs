use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, GgufNode, NodeId, NodeType, Span, TokenKind, TreeBuilder, Uast};

use crate::{GgufError, GgufTensor, GgufValue};

/// A GGUF container, read into the parts the format declares.
///
/// The parts are the header counts, the table of metadata key-value pairs, and
/// the table of tensor descriptors. The tensor data itself is not read: a
/// checkpoint is gigabytes, and what a reader of the tree wants is the tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufFile {
    pub version: u32,
    pub metadata: Vec<(String, GgufValue)>,
    pub tensors: Vec<GgufTensor>,
    /// The alignment the data section starts on, which the container declares in
    /// its metadata and defaults to 32.
    pub alignment: u64,
    /// The offset the tensor data begins at.
    pub data_offset: u64,
}

impl GgufFile {
    /// The value recorded under `key`, when the container holds it.
    pub fn metadata_value(&self, key: &str) -> Option<&GgufValue> {
        self.metadata
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    /// The tensor declared under `name`, when the container holds it.
    pub fn tensor(&self, name: &str) -> Option<&GgufTensor> {
        self.tensors.iter().find(|tensor| tensor.name == name)
    }

    /// The container as a spine tree, under a root that names the gguf dialect.
    ///
    /// Every node carries an empty span, because a binary container is not text
    /// and has no source offsets for the tree to index; where a part sits is in
    /// the tensor offsets and the data offset, which are attributes.
    pub fn to_uast(&self) -> Result<Uast, GgufError> {
        let mut builder = TreeBuilder::new();

        let header = builder.push_leaf(
            GgufNode::Header.node_type(),
            Span::EMPTY,
            vec![
                (
                    "version".to_string(),
                    AttributeValue::Integer(i64::from(self.version)),
                ),
                (
                    "tensors".to_string(),
                    AttributeValue::Integer(count(self.tensors.len())?),
                ),
                (
                    "metadata".to_string(),
                    AttributeValue::Integer(count(self.metadata.len())?),
                ),
            ],
        )?;

        let mut children = vec![header];
        for (key, value) in &self.metadata {
            let values = value_tokens(&mut builder, value)?;
            children.push(builder.push(
                GgufNode::Metadata.node_type(),
                Span::EMPTY,
                vec![("key".to_string(), AttributeValue::Text(key.clone()))],
                &values,
            )?);
        }
        for tensor in &self.tensors {
            let mut shape = Vec::new();
            for dimension in &tensor.shape {
                shape.push(token(&mut builder, &dimension.to_string())?);
            }
            children.push(builder.push(
                GgufNode::Tensor.node_type(),
                Span::EMPTY,
                vec![
                    (
                        "name".to_string(),
                        AttributeValue::Text(tensor.name.clone()),
                    ),
                    (
                        "type".to_string(),
                        AttributeValue::Integer(i64::from(tensor.value_type)),
                    ),
                    (
                        "offset".to_string(),
                        AttributeValue::Integer(integer(tensor.offset)?),
                    ),
                ],
                &shape,
            )?);
        }

        let model = builder.push(
            GgufNode::Model.node_type(),
            Span::EMPTY,
            vec![
                (
                    "alignment".to_string(),
                    AttributeValue::Integer(integer(self.alignment)?),
                ),
                (
                    "data_offset".to_string(),
                    AttributeValue::Integer(integer(self.data_offset)?),
                ),
            ],
            &children,
        )?;
        let root = builder.push(
            NodeType::ROOT,
            Span::EMPTY,
            vec![("language".to_string(), AttributeValue::Text("gguf".into()))],
            &[model],
        )?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(GgufError::Tree)
    }
}

/// One token per value, or one per element when the value is an array.
fn value_tokens(builder: &mut TreeBuilder, value: &GgufValue) -> Result<Vec<NodeId>, GgufError> {
    match value {
        GgufValue::Array(values) => values
            .iter()
            .map(|element| token(builder, &element.to_string()))
            .collect(),
        scalar => Ok(vec![token(builder, &scalar.to_string())?]),
    }
}

/// A token leaf whose kind follows the text it carries.
///
/// A container is not text, so a token has no span to read its text from. The
/// text is carried in an attribute instead, which is what makes a value or a
/// dimension recoverable from the tree alone.
fn token(builder: &mut TreeBuilder, text: &str) -> Result<NodeId, GgufError> {
    Ok(builder.push_leaf(
        NodeType::TOKEN,
        Span::EMPTY,
        vec![
            (
                "kind".to_string(),
                AttributeValue::Text(TokenKind::of_text(text).as_str().to_string()),
            ),
            ("text".to_string(), AttributeValue::Text(text.to_string())),
        ],
    )?)
}

/// A container count as an attribute.
fn count(value: usize) -> Result<i64, GgufError> {
    integer(value as u64)
}

/// A container number as an attribute.
fn integer(value: u64) -> Result<i64, GgufError> {
    i64::try_from(value).map_err(|_| GgufError::Unrepresentable(value))
}
