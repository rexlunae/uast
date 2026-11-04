use serde::{Deserialize, Serialize};

use crate::{GgufError, GgufFile, GgufTensor, GgufValue};

/// A reader for the GGUF container the checkpoints under `/tank/share/models`
/// are written in.
///
/// The container opens with its magic, a version, and the two table lengths;
/// the tables follow, and the tensor data starts after them at the alignment the
/// metadata declares. The reader stops at the data section: the tables are what
/// the tree holds.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufParser;

impl GgufParser {
    /// Reads a container from its bytes.
    pub fn parse(bytes: &[u8]) -> Result<GgufFile, GgufError> {
        let mut input = bytes;
        if take(&mut input, 4)? != b"GGUF" {
            return Err(GgufError::NotGguf);
        }
        let version = u32_of(&mut input)?;
        // Version 1 stores its strings and lengths differently, and only 2 and 3
        // are read here.
        if !(2..=3).contains(&version) {
            return Err(GgufError::UnsupportedVersion(version));
        }
        let tensor_count = length_of(&mut input)?;
        let metadata_count = length_of(&mut input)?;

        let mut metadata = Vec::new();
        for _ in 0..metadata_count {
            let key = string_of(&mut input)?;
            let kind = u32_of(&mut input)?;
            metadata.push((key, value_of(&mut input, kind)?));
        }

        let mut tensors = Vec::new();
        for _ in 0..tensor_count {
            let name = string_of(&mut input)?;
            let dimensions = u32_of(&mut input)?;
            let mut shape = Vec::new();
            for _ in 0..dimensions {
                shape.push(length_of(&mut input)?);
            }
            tensors.push(GgufTensor {
                name,
                shape,
                value_type: u32_of(&mut input)?,
                offset: length_of(&mut input)?,
            });
        }

        let alignment = match metadata
            .iter()
            .find(|(key, _)| key == "general.alignment")
            .map(|(_, value)| value)
        {
            Some(GgufValue::Uint32(value)) => u64::from(*value),
            Some(GgufValue::Uint64(value)) => *value,
            _ => 32,
        }
        .max(1);
        let tables_end = (bytes.len() - input.len()) as u64;
        let data_offset = tables_end.next_multiple_of(alignment);

        Ok(GgufFile {
            version,
            metadata,
            tensors,
            alignment,
            data_offset,
        })
    }
}

/// One value of the type the container declares.
fn value_of(input: &mut &[u8], kind: u32) -> Result<GgufValue, GgufError> {
    Ok(match kind {
        0 => GgufValue::Uint8(u8_of(input)?),
        1 => GgufValue::Int8(i8_of(input)?),
        2 => GgufValue::Uint16(u16_of(input)?),
        3 => GgufValue::Int16(i16_of(input)?),
        4 => GgufValue::Uint32(u32_of(input)?),
        5 => GgufValue::Int32(i32_of(input)?),
        6 => GgufValue::Float32(u32_of(input)?),
        7 => GgufValue::Bool(u8_of(input)? != 0),
        8 => GgufValue::String(string_of(input)?),
        9 => {
            let element = u32_of(input)?;
            // The element type of a GGUF array is a scalar: an array of arrays
            // would recurse once per level without a bound.
            if element == 9 {
                return Err(GgufError::NestedArray);
            }
            let count = length_of(input)?;
            let mut values = Vec::new();
            for _ in 0..count {
                values.push(value_of(input, element)?);
            }
            GgufValue::Array(values)
        }
        10 => GgufValue::Uint64(length_of(input)?),
        11 => GgufValue::Int64(i64_of(input)?),
        12 => GgufValue::Float64(length_of(input)?),
        other => return Err(GgufError::UnknownValueType(other)),
    })
}

/// The next `count` bytes, which the reader must have.
fn take<'a>(input: &mut &'a [u8], count: usize) -> Result<&'a [u8], GgufError> {
    let (head, rest) = input.split_at_checked(count).ok_or(GgufError::Truncated)?;
    *input = rest;
    Ok(head)
}

fn u8_of(input: &mut &[u8]) -> Result<u8, GgufError> {
    Ok(take(input, 1)?[0])
}

fn i8_of(input: &mut &[u8]) -> Result<i8, GgufError> {
    Ok(u8_of(input)? as i8)
}

fn u16_of(input: &mut &[u8]) -> Result<u16, GgufError> {
    let bytes = take(input, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn i16_of(input: &mut &[u8]) -> Result<i16, GgufError> {
    Ok(u16_of(input)? as i16)
}

fn u32_of(input: &mut &[u8]) -> Result<u32, GgufError> {
    let bytes = take(input, 4)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn i32_of(input: &mut &[u8]) -> Result<i32, GgufError> {
    Ok(u32_of(input)? as i32)
}

fn length_of(input: &mut &[u8]) -> Result<u64, GgufError> {
    let bytes = take(input, 8)?;
    Ok(u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]))
}

fn i64_of(input: &mut &[u8]) -> Result<i64, GgufError> {
    Ok(length_of(input)? as i64)
}

/// A length-prefixed UTF-8 string.
fn string_of(input: &mut &[u8]) -> Result<String, GgufError> {
    let length = length_of(input)?;
    let length = usize::try_from(length).map_err(|_| GgufError::Truncated)?;
    let bytes = take(input, length)?;
    std::str::from_utf8(bytes)
        .map(str::to_string)
        .map_err(|_| GgufError::NotUtf8)
}

#[cfg(test)]
mod tests {
    use super::GgufParser;
    use crate::{GgufError, GgufValue};
    use uast_core::{GgufNode, NodeType, Uast};

    /// A string as the container writes it: a length, then the bytes.
    fn text(out: &mut Vec<u8>, value: &str) {
        out.extend_from_slice(&(value.len() as u64).to_le_bytes());
        out.extend_from_slice(value.as_bytes());
    }

    /// The container the tests read: a header, four metadata entries of
    /// different types, and one tensor descriptor.
    fn container() -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"GGUF");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&1u64.to_le_bytes());
        bytes.extend_from_slice(&4u64.to_le_bytes());

        // general.architecture: a string.
        text(&mut bytes, "general.architecture");
        bytes.extend_from_slice(&8u32.to_le_bytes());
        text(&mut bytes, "llama");

        // llama.block_count: a 32-bit count.
        text(&mut bytes, "llama.block_count");
        bytes.extend_from_slice(&4u32.to_le_bytes());
        bytes.extend_from_slice(&32u32.to_le_bytes());

        // llama.rope.freq_base: a 32-bit float.
        text(&mut bytes, "llama.rope.freq_base");
        bytes.extend_from_slice(&6u32.to_le_bytes());
        bytes.extend_from_slice(&10_000.0f32.to_le_bytes());

        // tokenizer.ggml.tokens: an array of two strings.
        text(&mut bytes, "tokenizer.ggml.tokens");
        bytes.extend_from_slice(&9u32.to_le_bytes());
        bytes.extend_from_slice(&8u32.to_le_bytes());
        bytes.extend_from_slice(&2u64.to_le_bytes());
        text(&mut bytes, "a");
        text(&mut bytes, "b");

        // One tensor: a name, two dimensions, a type and an offset.
        text(&mut bytes, "token_embd.weight");
        bytes.extend_from_slice(&2u32.to_le_bytes());
        bytes.extend_from_slice(&4u64.to_le_bytes());
        bytes.extend_from_slice(&8u64.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());

        let data_offset = (bytes.len() as u64).next_multiple_of(32);
        bytes.resize(data_offset as usize, 0);
        bytes
    }

    #[test]
    fn reads_the_tables_the_container_declares() {
        let container = container();
        let file = GgufParser::parse(&container).expect("a container parses");

        assert_eq!(file.version, 3);
        assert_eq!(file.metadata.len(), 4);
        assert_eq!(file.tensors.len(), 1);
        assert_eq!(
            file.metadata_value("general.architecture"),
            Some(&GgufValue::String("llama".to_string()))
        );
        assert_eq!(
            file.metadata_value("llama.block_count"),
            Some(&GgufValue::Uint32(32))
        );
        assert_eq!(
            file.metadata_value("llama.rope.freq_base")
                .and_then(GgufValue::as_f32),
            Some(10_000.0)
        );
        let tokens = file
            .metadata_value("tokenizer.ggml.tokens")
            .and_then(GgufValue::elements)
            .expect("the token list is an array");
        assert_eq!(tokens.len(), 2);

        let tensor = file.tensor("token_embd.weight").expect("the tensor");
        assert_eq!(tensor.shape, vec![4, 8]);
        assert_eq!(tensor.len(), 32);
        assert_eq!(tensor.offset, 0);
    }

    #[test]
    fn the_data_section_starts_at_the_declared_alignment() {
        let file = GgufParser::parse(&container()).expect("a container parses");

        // The container declares no alignment, so the default 32 holds and the
        // tables are padded to it.
        assert_eq!(file.alignment, 32);
        assert_eq!(file.data_offset % 32, 0);
        assert_eq!(file.data_offset, container().len() as u64);
    }

    #[test]
    fn a_tensor_payload_position_is_recoverable_from_the_tree() {
        let file = GgufParser::parse(&container()).expect("a container parses");
        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        // The model says where the data section starts, so the relative tensor
        // offset turns into a file offset without the parser.
        let model = tree.body().expect("a root has one body");
        let data_offset = match tree.node(model).attribute("data_offset") {
            Some(uast_core::AttributeValue::Integer(offset)) => *offset as u64,
            other => panic!("expected an integer data offset, got {other:?}"),
        };

        let tensor = *tree.node(model).children.last().expect("a tensor");
        let offset = match tree.node(tensor).attribute("offset") {
            Some(uast_core::AttributeValue::Integer(offset)) => *offset as u64,
            other => panic!("expected an integer offset, got {other:?}"),
        };

        assert_eq!(
            data_offset + offset,
            file.data_offset + file.tensors[0].offset
        );
    }

    #[test]
    fn the_container_becomes_a_tree_under_a_gguf_root() {
        let file = GgufParser::parse(&container()).expect("a container parses");
        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        let root = tree.node(tree.root());
        assert_eq!(root.node_type, NodeType::ROOT);
        assert_eq!(
            root.attribute("language"),
            Some(&uast_core::AttributeValue::Text("gguf".to_string()))
        );

        let model = tree.body().expect("a root has one body");
        assert_eq!(tree.node(model).node_type, GgufNode::Model.node_type());
        // The header, the four metadata entries and the tensor.
        assert_eq!(tree.node(model).children.len(), 6);

        let header = tree.node(model).children[0];
        assert_eq!(tree.node(header).node_type, GgufNode::Header.node_type());
        assert_eq!(
            tree.node(header).attribute("version"),
            Some(&uast_core::AttributeValue::Integer(3))
        );
        assert_eq!(
            tree.node(header).attribute("metadata"),
            Some(&uast_core::AttributeValue::Integer(4))
        );

        // The model says where the data section starts, so a tensor offset can be
        // resolved from the tree alone.
        assert_eq!(
            tree.node(model).attribute("data_offset"),
            Some(&uast_core::AttributeValue::Integer(file.data_offset as i64))
        );
        assert_eq!(
            tree.node(model).attribute("alignment"),
            Some(&uast_core::AttributeValue::Integer(32))
        );

        let entry = tree.node(model).children[1];
        assert_eq!(tree.node(entry).node_type, GgufNode::Metadata.node_type());
        assert_eq!(
            tree.node(entry).attribute("key"),
            Some(&uast_core::AttributeValue::Text(
                "general.architecture".to_string()
            ))
        );
        // A container has no text to read a token from, so the value is in the
        // token itself.
        let value = tree.node(entry).children[0];
        assert_eq!(
            tree.node(value).attribute("text"),
            Some(&uast_core::AttributeValue::Text("llama".to_string()))
        );

        let tensor = tree.node(model).children[5];
        assert_eq!(tree.node(tensor).node_type, GgufNode::Tensor.node_type());
        assert_eq!(tree.node(tensor).children.len(), 2);
    }

    #[test]
    fn an_array_of_arrays_is_refused() {
        let mut container = b"GGUF".to_vec();
        container.extend_from_slice(&3u32.to_le_bytes());
        container.extend_from_slice(&0u64.to_le_bytes());
        container.extend_from_slice(&1u64.to_le_bytes());
        text(&mut container, "general.architecture");
        container.extend_from_slice(&9u32.to_le_bytes());
        container.extend_from_slice(&9u32.to_le_bytes());
        container.extend_from_slice(&1u64.to_le_bytes());

        assert_eq!(GgufParser::parse(&container), Err(GgufError::NestedArray));
    }

    #[test]
    fn a_file_that_is_not_a_container_is_refused() {
        assert_eq!(GgufParser::parse(b"NOPE"), Err(GgufError::NotGguf));
        assert_eq!(GgufParser::parse(b""), Err(GgufError::Truncated));
    }

    #[test]
    fn a_truncated_container_is_refused() {
        let container = container();

        assert_eq!(
            GgufParser::parse(&container[..10]),
            Err(GgufError::Truncated)
        );
    }

    #[test]
    fn a_version_this_reader_does_not_know_is_refused() {
        let mut container = b"GGUF".to_vec();
        container.extend_from_slice(&1u32.to_le_bytes());
        container.extend_from_slice(&0u64.to_le_bytes());
        container.extend_from_slice(&0u64.to_le_bytes());

        assert_eq!(
            GgufParser::parse(&container),
            Err(GgufError::UnsupportedVersion(1))
        );
    }

    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn reads_a_real_checkpoint() {
        let path = "/tank/share/models/DeepSeek-V2-Lite.Q4_K_M.gguf";
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let file = GgufParser::parse(&bytes).expect("the checkpoint parses");

        assert_eq!(file.version, 3);
        assert_eq!(
            file.metadata_value("general.architecture"),
            Some(&GgufValue::String("deepseek2".to_string()))
        );
        assert_eq!(
            file.metadata_value("deepseek2.block_count"),
            Some(&GgufValue::Uint32(27))
        );
        assert_eq!(file.tensors.len(), 377);
        assert_eq!(file.data_offset % file.alignment, 0);
    }
}
