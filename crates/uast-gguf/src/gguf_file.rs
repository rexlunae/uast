use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, GgufNode, NodeId, NodeType, Span, TokenKind, TreeBuilder, Uast};

use crate::{
    GgufError, GgufFileType, GgufSplit, GgufTensor, GgufTokenType, GgufValue, GgufValueType,
    GgufWellKnownKey,
};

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

    /// The quantization the container declares for itself.
    ///
    /// `general.file_type` is one of the two keys the format gives a meaning to
    /// beyond its value: the integer is a name from a table the format owns.
    pub fn file_type(&self) -> Option<GgufFileType> {
        let code = self
            .metadata_value(GgufWellKnownKey::FileType.key())?
            .as_u64()?;
        u32::try_from(code).ok().map(GgufFileType::from_code)
    }

    /// The type of each entry of the vocabulary, when the container declares it.
    pub fn token_types(&self) -> Option<Vec<GgufTokenType>> {
        self.metadata_value(GgufWellKnownKey::TokenType.key())?
            .elements()?
            .iter()
            .map(|value| {
                let code = u32::try_from(value.as_u64()?).ok()?;
                Some(GgufTokenType::from_code(code))
            })
            .collect()
    }

    /// Where the payload of this file ends, from its descriptors.
    ///
    /// The largest `offset + bytes` over the tensors — not the sum of their
    /// extents. A container may leave padding between tensors so each one starts
    /// at the declared alignment, and a sum would understate the payload by that
    /// padding: a file that stops before a later tensor could then pass a length
    /// check.
    ///
    /// `None` when a tensor's type has no layout here, so the end is unknown.
    pub fn payload_end(&self) -> Option<u64> {
        let mut end = 0u64;
        for tensor in &self.tensors {
            end = end.max(tensor.offset.checked_add(tensor.bytes()?)?);
        }
        Some(end)
    }

    /// Where this file sits in a split checkpoint, when the container says so.
    ///
    /// A large checkpoint is written as `split.count` numbered files, and each
    /// one records its own number. Without it, a file that holds 659 of a
    /// model's 1131 tensors looks like a model with 659 tensors.
    pub fn split(&self) -> Option<GgufSplit> {
        let number = self
            .metadata_value(GgufWellKnownKey::SplitNumber.key())?
            .as_u64()?;
        let count = self
            .metadata_value(GgufWellKnownKey::SplitCount.key())?
            .as_u64()?;
        let tensors = self
            .metadata_value(GgufWellKnownKey::SplitTensorsCount.key())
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
        let model = self.push_model(&mut builder)?;
        // A container is not text: `Root.language` defaults to `und` and there is
        // no language to name, so the attribute is left out and the dialect is
        // the body's `(dialect, type)` pair.
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[model])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(GgufError::Tree)
    }

    /// Pushes this file's model node into a caller's builder.
    ///
    /// A whole file and one file of a split checkpoint are the same node, so the
    /// projection lives here and both callers share it rather than one copying
    /// the other's tree.
    pub(crate) fn push_model(&self, builder: &mut TreeBuilder) -> Result<NodeId, GgufError> {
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
            let values = value_tokens(builder, key, value)?;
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
                // A dimension is a count, and counts are numbers.
                shape.push(token(
                    builder,
                    kind_of(GgufValueType::Uint64),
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
        Ok(model)
    }
}

/// One token per value, or one per element when the value is an array.
///
/// A value's text is the container's own word for it when the format gives one:
/// `general.file_type` and `tokenizer.ggml.token_type` are integers from closed
/// sets the format owns, and a tree that says `MOSTLY_Q4_K_M` and `control`
/// needs no lookup table beside it.
fn value_tokens(
    builder: &mut TreeBuilder,
    key: &str,
    value: &GgufValue,
) -> Result<Vec<NodeId>, GgufError> {
    match value {
        GgufValue::Array { element, elements } => elements
            .iter()
            .map(|value| {
                let (kind, text) = token_parts(key, *element, value);
                token(builder, kind, &text)
            })
            .collect(),
        scalar => {
            let (kind, text) = token_parts(key, scalar.value_type(), scalar);
            Ok(vec![token(builder, kind, &text)?])
        }
    }
}

/// The kind and the text of the token one value becomes.
///
/// A value the format names is a word: `control` is not a number that happens to
/// be spelled with letters, and the declared integer type it came from is still
/// on the entry that owns it. A value the format does not name keeps the kind of
/// its declared type, so a negative number stays a number.
fn token_parts(key: &str, value_type: GgufValueType, value: &GgufValue) -> (TokenKind, String) {
    match named_text(key, value) {
        Some(name) => (TokenKind::Word, name),
        None => (kind_of(value_type), value.to_string()),
    }
}

/// The format's own name for a value, when it has one.
///
/// The text a value answers to when the container's vocabulary names it.
fn named_text(key: &str, value: &GgufValue) -> Option<String> {
    let code = |value: &GgufValue| value.as_u64().and_then(|code| u32::try_from(code).ok());

    match GgufWellKnownKey::from_key(key)? {
        GgufWellKnownKey::FileType => {
            code(value).map(|code| GgufFileType::from_code(code).to_string())
        }
        GgufWellKnownKey::TokenType => {
            code(value).map(|code| GgufTokenType::from_code(code).to_string())
        }
        _ => None,
    }
}

/// A token leaf whose kind its caller decided.
///
/// A container is not text, so a token has no span to read its text from. The
/// text is carried in an attribute instead, which is what makes a value or a
/// dimension recoverable from the tree alone.
fn token(builder: &mut TreeBuilder, kind: TokenKind, text: &str) -> Result<NodeId, GgufError> {
    Ok(builder.push_leaf(
        NodeType::TOKEN,
        Span::EMPTY,
        vec![
            (
                "kind".to_string(),
                AttributeValue::Text(kind.as_str().to_string()),
            ),
            ("text".to_string(), AttributeValue::Text(text.to_string())),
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

#[cfg(test)]
mod tests {
    use super::GgufFile;
    use crate::{GgufTensor, GgufTensorType};

    fn file_with(tensors: Vec<GgufTensor>) -> GgufFile {
        GgufFile {
            version: 3,
            metadata: Vec::new(),
            tensors,
            alignment: 32,
            data_offset: 1024,
        }
    }

    #[test]
    fn the_payload_ends_at_the_last_tensor_not_at_the_sum_of_extents() {
        // Two one-value F32 tensors, the second starting at the alignment.
        let file = file_with(vec![
            GgufTensor {
                name: "a".to_string(),
                shape: vec![1],
                value_type: GgufTensorType::F32,
                offset: 0,
            },
            GgufTensor {
                name: "b".to_string(),
                shape: vec![1],
                value_type: GgufTensorType::F32,
                offset: 32,
            },
        ]);

        // The extents sum to 8, and a payload of 8 bytes would be missing the
        // second tensor: the end is 32 + 4.
        assert_eq!(file.payload_end(), Some(36));
    }

    #[test]
    fn an_unknown_type_leaves_the_end_unknown() {
        let file = file_with(vec![GgufTensor {
            name: "odd".to_string(),
            shape: vec![256],
            value_type: GgufTensorType::Other(77),
            offset: 0,
        }]);

        assert_eq!(file.payload_end(), None);
    }

    #[test]
    fn no_tensors_end_at_the_start_of_the_payload() {
        assert_eq!(file_with(Vec::new()).payload_end(), Some(0));
    }
}
