use std::fmt;

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, GgufNode, NodeId, NodeType, Span, TokenKind, TreeBuilder, Uast};

use crate::{GgufError, GgufSplit, GgufTensor, GgufValue, GgufValueType};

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

    /// The declared type of the value recorded under `key`.
    pub fn metadata_type(&self, key: &str) -> Option<GgufValueType> {
        self.metadata_value(key).map(GgufValue::value_type)
    }

    /// The tensor declared under `name`, when the container holds it.
    pub fn tensor(&self, name: &str) -> Option<&GgufTensor> {
        self.tensors.iter().find(|tensor| tensor.name == name)
    }

    /// The bytes every tensor needs, when each type's layout is known.
    ///
    /// `None` when a tensor's type has no layout here. A caller comparing
    /// `data_offset + data_bytes()` with the length of the file it holds learns
    /// whether that file is whole or a truncated download.
    pub fn data_bytes(&self) -> Option<u64> {
        let mut total = 0u64;
        for tensor in &self.tensors {
            total = total.checked_add(tensor.bytes()?)?;
        }
        Some(total)
    }

    /// Where this file sits in a split checkpoint, when the container says so.
    ///
    /// A large checkpoint is written as `split.count` numbered files, and each
    /// one records its own number. Without it, a file that holds 659 of a
    /// model's 1131 tensors looks like a model with 659 tensors.
    pub fn split(&self) -> Option<GgufSplit> {
        let number = self.metadata_value("split.no")?.as_u64()?;
        let count = self.metadata_value("split.count")?.as_u64()?;
        let tensors = self
            .metadata_value("split.tensors.count")
            .and_then(GgufValue::as_u64);

        Some(GgufSplit::new(
            u32::try_from(number).ok()?,
            u32::try_from(count).ok()?,
            tensors.and_then(|value| u32::try_from(value).ok()),
        ))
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
            let mut attributes = vec![
                ("key".to_string(), AttributeValue::Text(key.clone())),
                (
                    "type".to_string(),
                    AttributeValue::Text(value.value_type().name().to_string()),
                ),
            ];
            // An array declares one element type for all its values, and an
            // empty array could not say what that type was from its contents.
            if let Some(element) = value.element_type() {
                attributes.push((
                    "element".to_string(),
                    AttributeValue::Text(element.name().to_string()),
                ));
            }
            children.push(builder.push(
                GgufNode::Metadata.node_type(),
                Span::EMPTY,
                attributes,
                &values,
            )?);
        }
        for tensor in &self.tensors {
            let mut shape = Vec::new();
            for dimension in &tensor.shape {
                shape.push(token(
                    &mut builder,
                    GgufValueType::Uint64,
                    &dimension.to_string(),
                )?);
            }
            let mut attributes = vec![
                (
                    "name".to_string(),
                    AttributeValue::Text(tensor.name.clone()),
                ),
                (
                    "type".to_string(),
                    AttributeValue::Text(tensor.value_type.to_string()),
                ),
                (
                    "offset".to_string(),
                    AttributeValue::Integer(integer(tensor.offset)?),
                ),
            ];
            // The extent is what the type's block layout says the shape costs on
            // disk, which no reader of the tree could work out without that
            // layout.
            if let Some(bytes) = tensor.bytes() {
                attributes.push((
                    "bytes".to_string(),
                    AttributeValue::Integer(integer(bytes)?),
                ));
            }
            children.push(builder.push(
                GgufNode::Tensor.node_type(),
                Span::EMPTY,
                attributes,
                &shape,
            )?);
        }

        let model = builder.push(
            GgufNode::Model.node_type(),
            Span::EMPTY,
            model_attributes(self)?,
            &children,
        )?;
        // A container is not text: `Root.language` defaults to `und` and there is
        // no language to name, so the attribute is left out and the dialect is
        // the body's `(dialect, type)` pair.
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[model])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(GgufError::Tree)
    }
}

/// One token per value, or one per element when the value is an array.
fn value_tokens(builder: &mut TreeBuilder, value: &GgufValue) -> Result<Vec<NodeId>, GgufError> {
    match value {
        GgufValue::Array { element, elements } => elements
            .iter()
            .map(|value| token(builder, *element, value))
            .collect(),
        scalar => Ok(vec![token(builder, scalar.value_type(), scalar)?]),
    }
}

/// A token leaf whose kind follows the type the value was declared with.
///
/// A container is not text, so a token has no span to read its text from. The
/// text is carried in an attribute instead, which is what makes a value or a
/// dimension recoverable from the tree alone.
fn token(
    builder: &mut TreeBuilder,
    value_type: GgufValueType,
    value: &dyn fmt::Display,
) -> Result<NodeId, GgufError> {
    Ok(builder.push_leaf(
        NodeType::TOKEN,
        Span::EMPTY,
        vec![
            (
                "kind".to_string(),
                AttributeValue::Text(kind_of(value_type).as_str().to_string()),
            ),
            ("text".to_string(), AttributeValue::Text(value.to_string())),
        ],
    )?)
}

/// The token kind a value of this type answers to.
///
/// The kind follows the declared type, not the shape of the rendering: a
/// negative number is a number even though its first character is `-`, and a
/// boolean is a word even though its text is `true`. Reading the class off the
/// first character of the text, which is right for a text dialect, is wrong for
/// a container that has already said what each value is.
fn kind_of(value_type: GgufValueType) -> TokenKind {
    if value_type.is_numeric() {
        TokenKind::Number
    } else {
        TokenKind::Word
    }
}

/// The attributes of the checkpoint node.
fn model_attributes(file: &GgufFile) -> Result<Vec<(String, AttributeValue)>, GgufError> {
    let mut attributes = vec![
        (
            "alignment".to_string(),
            AttributeValue::Integer(integer(file.alignment)?),
        ),
        (
            "data_offset".to_string(),
            AttributeValue::Integer(integer(file.data_offset)?),
        ),
    ];

    // A checkpoint written as several files says which one this is, so a tree
    // can be placed in the set it belongs to.
    if let Some(split) = file.split() {
        attributes.push((
            "split_number".to_string(),
            AttributeValue::Integer(i64::from(split.number)),
        ));
        attributes.push((
            "split_count".to_string(),
            AttributeValue::Integer(i64::from(split.count)),
        ));
        if let Some(tensors) = split.tensors {
            attributes.push((
                "split_tensors".to_string(),
                AttributeValue::Integer(i64::from(tensors)),
            ));
        }
    }

    Ok(attributes)
}

/// A container count as an attribute.
fn count(value: usize) -> Result<i64, GgufError> {
    integer(value as u64)
}

/// A container number as an attribute.
fn integer(value: u64) -> Result<i64, GgufError> {
    i64::try_from(value).map_err(|_| GgufError::Unrepresentable(value))
}
