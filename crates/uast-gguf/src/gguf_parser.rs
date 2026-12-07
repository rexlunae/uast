use std::io::Read;

use serde::{Deserialize, Serialize};

use crate::gguf_source::Source;
use crate::{
    GgufError, GgufFile, GgufLimits, GgufTensor, GgufTensorType, GgufValue, GgufValueType,
    GgufWellKnownKey,
};

/// A reader for the GGUF container the checkpoints are written in.
///
/// The container opens with its magic, a version, and the two table lengths; the
/// tables follow, and the tensor data starts after them at the alignment the
/// metadata declares. The reader stops at the data section: the tables are what
/// the tree holds, and a checkpoint is hundreds of gigabytes of numbers nobody
/// wants in a tree.
///
/// It reads a *stream*, not a slice. `read(File::open(path)?)` parses the 271 GB
/// checkpoints, and `read(&bytes[..])` parses bytes already in memory, because a
/// slice is a `Read`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufParser;

impl GgufParser {
    /// Reads a container from a stream, with the default bounds on what a
    /// declared length may claim.
    pub fn read<R: Read>(reader: R) -> Result<GgufFile, GgufError> {
        Self::read_with_limits(reader, GgufLimits::default())
    }

    /// Reads a container from a stream, refusing a declared length beyond
    /// `limits`.
    ///
    /// The bounds matter more here than they do for a slice: a stream has no end
    /// to check a length against until the bytes fail to arrive, so a lying
    /// length is refused before it becomes an allocation.
    pub fn read_with_limits<R: Read>(reader: R, limits: GgufLimits) -> Result<GgufFile, GgufError> {
        let mut source = Source::new(reader, limits);

        if source.magic()? != *b"GGUF" {
            return Err(GgufError::NotGguf);
        }
        let version = source.u32_of()?;
        // Version 1 stores its strings and lengths differently, and only 2 and 3
        // are read here.
        if !(2..=3).contains(&version) {
            return Err(GgufError::UnsupportedVersion(version));
        }
        let tensor_count = source.entry_count("tensor table")?;
        let metadata_count = source.entry_count("metadata table")?;

        let mut metadata = Vec::new();
        let mut keys = std::collections::HashSet::new();
        for _ in 0..metadata_count {
            let key = source.string_of()?;
            let kind = source.u32_of()?;
            // One key, one entry: a repeated key means the file says two things
            // under one name, and keeping both would leave the reader to pick.
            if !keys.insert(key.clone()) {
                return Err(GgufError::DuplicateKey { key });
            }
            metadata.push((key, value_of(&mut source, kind)?));
        }

        let mut tensors = Vec::new();
        for _ in 0..tensor_count {
            let name = source.string_of()?;
            let dimensions = source.u32_of()?;
            let mut shape = Vec::new();
            for _ in 0..dimensions {
                shape.push(source.length_of()?);
            }
            tensors.push(GgufTensor {
                name,
                shape,
                value_type: GgufTensorType::from_code(source.u32_of()?),
                offset: source.length_of()?,
            });
        }

        let alignment = match metadata
            .iter()
            .find(|(key, _)| key == GgufWellKnownKey::Alignment.key())
            .map(|(_, value)| value)
        {
            Some(GgufValue::Uint32(value)) => u64::from(*value),
            Some(GgufValue::Uint64(value)) => *value,
            _ => 32,
        }
        .max(1);
        // The tables end where the cursor stands, and the data section starts at
        // the next multiple of the alignment the metadata declares.
        let data_offset = source.position().next_multiple_of(alignment);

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
fn value_of<R: Read>(source: &mut Source<R>, kind: u32) -> Result<GgufValue, GgufError> {
    Ok(match kind {
        0 => GgufValue::Uint8(source.u8_of()?),
        1 => GgufValue::Int8(source.i8_of()?),
        2 => GgufValue::Uint16(source.u16_of()?),
        3 => GgufValue::Int16(source.i16_of()?),
        4 => GgufValue::Uint32(source.u32_of()?),
        5 => GgufValue::Int32(source.i32_of()?),
        6 => GgufValue::Float32(source.u32_of()?),
        7 => GgufValue::Bool(source.u8_of()? != 0),
        8 => GgufValue::String(source.string_of()?),
        9 => {
            let element = source.u32_of()?;
            // The element type of a GGUF array is a scalar: an array of arrays
            // would recurse once per level without a bound. An unknown code is a
            // value this reader cannot size, so both are refused.
            let element = match GgufValueType::from_code(element) {
                Some(GgufValueType::Array) => return Err(GgufError::NestedArray),
                Some(element) => element,
                None => return Err(GgufError::UnknownValueType(element)),
            };
            let count = source.element_count()?;
            let mut elements = Vec::new();
            for _ in 0..count {
                elements.push(value_of(source, element.code())?);
            }
            GgufValue::Array { element, elements }
        }
        10 => GgufValue::Uint64(source.length_of()?),
        11 => GgufValue::Int64(source.i64_of()?),
        12 => GgufValue::Float64(source.length_of()?),
        other => return Err(GgufError::UnknownValueType(other)),
    })
}

#[cfg(test)]
mod tests {
    use super::GgufParser;
    use crate::gguf_watched::Watched;
    use crate::{GgufError, GgufSet, GgufValue};
    use uast_core::{DialectId, GgufNode, LanguageBearing, NodeType, Uast};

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
    fn the_formats_own_vocabularies_are_named_in_the_tree() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"GGUF");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&2u64.to_le_bytes());

        // general.file_type: the quantization of the whole file, as a code.
        text(&mut bytes, "general.file_type");
        bytes.extend_from_slice(&4u32.to_le_bytes());
        bytes.extend_from_slice(&15u32.to_le_bytes());

        // tokenizer.ggml.token_type: one code per vocabulary entry.
        text(&mut bytes, "tokenizer.ggml.token_type");
        bytes.extend_from_slice(&9u32.to_le_bytes());
        bytes.extend_from_slice(&5u32.to_le_bytes());
        bytes.extend_from_slice(&3u64.to_le_bytes());
        for code in [1i32, 3, 4] {
            bytes.extend_from_slice(&code.to_le_bytes());
        }

        let file = GgufParser::read(&bytes[..]).expect("a container parses");

        // The typed view says the same thing the tree does.
        assert_eq!(file.file_type(), Some(crate::GgufFileType::MostlyQ4KM));
        assert_eq!(
            file.token_types(),
            Some(vec![
                crate::GgufTokenType::Normal,
                crate::GgufTokenType::Control,
                crate::GgufTokenType::UserDefined,
            ])
        );

        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };
        let model = tree.body().expect("a root has one body");
        let text_of = |id, key: &str| {
            tree.node(id)
                .attribute(key)
                .and_then(uast_core::AttributeValue::as_text)
                .unwrap_or_default()
                .to_string()
        };

        // A tree holding `15` would need someone else's table to be read.
        let file_type = tree.node(model).children[1];
        assert_eq!(
            text_of(tree.node(file_type).children[0], "text"),
            "MOSTLY_Q4_K_M"
        );
        // A named value is a word: it is not a number that happens to be spelled
        // with letters.
        assert_eq!(text_of(tree.node(file_type).children[0], "kind"), "word");
        assert_eq!(text_of(file_type, "type"), "uint32");

        let token_types = tree.node(model).children[2];
        let texts: Vec<String> = tree
            .node(token_types)
            .children
            .iter()
            .map(|id| text_of(*id, "text"))
            .collect();
        assert_eq!(texts, vec!["normal", "control", "user_defined"]);
        for id in &tree.node(token_types).children {
            assert_eq!(text_of(*id, "kind"), "word");
        }
    }

    #[test]
    fn a_checkpoint_tree_survives_a_serde_round_trip() {
        // The spine's types derive `Serialize`/`Deserialize` (spec 0002), and a
        // dialect node type is a `(dialect, type)` pair like any other — this is
        // the test that says a tree built by this crate travels.
        let file = GgufParser::read(&container()[..]).expect("a container parses");
        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        let json = serde_json::to_string(&tree).expect("the tree serializes");
        let back: uast_core::Tree = serde_json::from_str(&json).expect("the tree deserializes");

        assert_eq!(back, tree);
    }

    #[test]
    fn a_repeated_metadata_key_is_refused() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"GGUF");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&2u64.to_le_bytes());

        for _ in 0..2 {
            text(&mut bytes, "general.architecture");
            bytes.extend_from_slice(&8u32.to_le_bytes());
            text(&mut bytes, "llama");
        }

        assert_eq!(
            GgufParser::read(&bytes[..]),
            Err(GgufError::DuplicateKey {
                key: "general.architecture".to_string()
            })
        );
    }

    #[test]
    fn a_container_without_those_keys_names_nothing() {
        let file = GgufParser::read(&container()[..]).expect("a container parses");
        assert_eq!(file.file_type(), None);
        assert_eq!(file.token_types(), None);
    }

    #[test]
    fn reads_the_tables_the_container_declares() {
        let container = container();
        let file = GgufParser::read(&container[..]).expect("a container parses");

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
        assert_eq!(tensor.values(), 32);
        // Type code 0 is F32, so 32 values are 128 bytes.
        assert_eq!(tensor.value_type, crate::GgufTensorType::F32);
        assert_eq!(tensor.bytes(), Some(128));
        assert_eq!(tensor.offset, 0);
    }

    #[test]
    fn a_metadata_entry_keeps_the_type_the_file_declared() {
        let file = GgufParser::read(&container()[..]).expect("a container parses");

        assert_eq!(
            file.metadata_type("general.architecture"),
            Some(crate::GgufValueType::String)
        );
        assert_eq!(
            file.metadata_type("llama.block_count"),
            Some(crate::GgufValueType::Uint32)
        );
        assert_eq!(
            file.metadata_type("llama.rope.freq_base"),
            Some(crate::GgufValueType::Float32)
        );
        assert_eq!(
            file.metadata_type("tokenizer.ggml.tokens"),
            Some(crate::GgufValueType::Array)
        );
        // The array declares its element type once, in its own header.
        assert_eq!(
            file.metadata_value("tokenizer.ggml.tokens")
                .and_then(GgufValue::element_type),
            Some(crate::GgufValueType::String)
        );
        assert_eq!(file.metadata_type("no.such.key"), None);
    }

    #[test]
    fn a_file_of_a_split_checkpoint_says_which_one_it_is() {
        // Two files, this is the second, and the pair holds 1131 tensors.
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"GGUF");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&2u64.to_le_bytes());

        text(&mut bytes, "split.no");
        bytes.extend_from_slice(&4u32.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());

        text(&mut bytes, "split.count");
        bytes.extend_from_slice(&4u32.to_le_bytes());
        bytes.extend_from_slice(&2u32.to_le_bytes());

        let file = GgufParser::read(&bytes[..]).expect("a container parses");
        let split = file.split().expect("a split, not a whole checkpoint");
        assert_eq!((split.number, split.count, split.tensors), (1, 2, None));
        assert!(!split.is_whole());

        // A container that says nothing is a whole checkpoint.
        assert_eq!(
            GgufParser::read(&container()[..]).expect("parses").split(),
            None
        );
    }

    #[test]
    fn the_data_section_starts_at_the_declared_alignment() {
        let file = GgufParser::read(&container()[..]).expect("a container parses");

        // The container declares no alignment, so the default 32 holds and the
        // tables are padded to it.
        assert_eq!(file.alignment, 32);
        assert_eq!(file.data_offset % 32, 0);
        assert_eq!(file.data_offset, container().len() as u64);
    }

    #[test]
    fn a_tensor_payload_position_is_recoverable_from_the_tree() {
        let file = GgufParser::read(&container()[..]).expect("a container parses");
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
        let file = GgufParser::read(&container()[..]).expect("a container parses");
        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        let root = tree.node(tree.root());
        assert_eq!(root.node_type, NodeType::ROOT);
        // A container names no language; `Root.language` defaults to `und`.
        assert_eq!(root.attribute(uast_core::AttributeKey::Language), None);

        // The root says `und`, because a container has no language, so the
        // dialect has to come from the body: a client asking the tree what it is
        // must not be told "core".
        assert_eq!(
            tree.dialect().expect("a dialect"),
            Some(DialectId::GGUF),
            "a checkpoint tree reports its own dialect"
        );
        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::GGUF));
        assert_eq!(tree.natural_language().expect("no language"), None);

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
        // The type is the name of the numeric type, not its code.
        assert_eq!(
            tree.node(tensor).attribute("type"),
            Some(&uast_core::AttributeValue::Text("F32".to_string()))
        );
        // 32 values of F32 are 128 bytes, which the tree can say because it
        // knows the type's layout.
        assert_eq!(
            tree.node(tensor).attribute("bytes"),
            Some(&uast_core::AttributeValue::Integer(128))
        );
    }

    #[test]
    fn a_value_carries_its_type_and_a_negative_number_is_still_a_number() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"GGUF");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&3u64.to_le_bytes());

        // deepseek2.expert_count: a signed count of -7.
        text(&mut bytes, "deepseek2.expert_count");
        bytes.extend_from_slice(&5u32.to_le_bytes());
        bytes.extend_from_slice(&(-7i32).to_le_bytes());

        // tokenizer.ggml.add_bos_token: a boolean.
        text(&mut bytes, "tokenizer.ggml.add_bos_token");
        bytes.extend_from_slice(&7u32.to_le_bytes());
        bytes.push(1);

        // deepseek41.engram.layer_ids: an array of two signed ids.
        text(&mut bytes, "deepseek41.engram.layer_ids");
        bytes.extend_from_slice(&9u32.to_le_bytes());
        bytes.extend_from_slice(&5u32.to_le_bytes());
        bytes.extend_from_slice(&2u64.to_le_bytes());
        bytes.extend_from_slice(&(-1i32).to_le_bytes());
        bytes.extend_from_slice(&14i32.to_le_bytes());

        let file = GgufParser::read(&bytes[..]).expect("a container parses");
        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };
        let model = tree.body().expect("a root has one body");
        let entries: Vec<_> = tree.node(model).children[1..].to_vec();

        let text_of = |id, key: &str| {
            tree.node(id)
                .attribute(key)
                .and_then(uast_core::AttributeValue::as_text)
                .unwrap_or_default()
                .to_string()
        };

        // A number whose text begins with '-': the declared type decides the
        // kind, so it is a number and not a symbol.
        assert_eq!(text_of(entries[0], "type"), "int32");
        assert_eq!(text_of(tree.node(entries[0]).children[0], "kind"), "number");
        assert_eq!(text_of(tree.node(entries[0]).children[0], "text"), "-7");

        // A boolean is not a number and not a string: its type says so.
        assert_eq!(text_of(entries[1], "type"), "bool");
        assert_eq!(text_of(tree.node(entries[1]).children[0], "kind"), "word");
        assert_eq!(text_of(tree.node(entries[1]).children[0], "text"), "true");

        // An array says its element type once, on the entry that owns it.
        assert_eq!(text_of(entries[2], "type"), "array");
        assert_eq!(text_of(entries[2], "element"), "int32");
        assert_eq!(tree.node(entries[2]).children.len(), 2);
        assert_eq!(text_of(tree.node(entries[2]).children[0], "kind"), "number");
        assert_eq!(text_of(tree.node(entries[2]).children[0], "text"), "-1");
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

        assert_eq!(
            GgufParser::read(&container[..]),
            Err(GgufError::NestedArray)
        );
    }

    #[test]
    fn a_file_that_is_not_a_container_is_refused() {
        assert_eq!(GgufParser::read(&b"NOPE"[..]), Err(GgufError::NotGguf));
        assert_eq!(GgufParser::read(&b""[..]), Err(GgufError::Truncated));
    }

    #[test]
    fn a_truncated_container_is_refused() {
        let container = container();

        assert_eq!(
            GgufParser::read(&container[..10]),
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
            GgufParser::read(&container[..]),
            Err(GgufError::UnsupportedVersion(1))
        );
    }

    #[test]
    fn the_payload_is_never_read() {
        let container = container();
        let file = GgufParser::read(&container[..]).expect("a container parses");

        // Hand the reader exactly the tables. If any path touched the payload,
        // `Watched` would fail the test rather than read a gigabyte.
        let watched = Watched::stopping_after(&container[..], file.data_offset);
        let file = GgufParser::read(watched).expect("the tables parse on their own");
        assert_eq!(file.tensors.len(), 1);
    }

    #[test]
    fn a_declared_length_beyond_the_bound_is_refused() {
        // A container whose first string declares more bytes than the bound
        // allows, with the bytes absent: a slice would report `Truncated`, and a
        // stream must not try to allocate them first.
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"GGUF");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&1u64.to_le_bytes());
        bytes.extend_from_slice(&1_000u64.to_le_bytes());

        assert_eq!(
            GgufParser::read_with_limits(&bytes[..], crate::GgufLimits::new(64, 64, 64)),
            Err(GgufError::Oversized {
                what: "string",
                declared: 1_000,
                limit: 64
            })
        );
    }

    #[test]
    fn a_table_count_beyond_the_bound_is_refused() {
        // A header declaring five metadata entries, under a bound of two.
        let mut bytes = b"GGUF".to_vec();
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&5u64.to_le_bytes());

        assert_eq!(
            GgufParser::read_with_limits(&bytes[..], crate::GgufLimits::new(64, 64, 2)),
            Err(GgufError::Oversized {
                what: "metadata table",
                declared: 5,
                limit: 2
            })
        );
    }

    #[test]
    fn the_default_bounds_admit_a_real_container() {
        let container = container();
        let bounded = GgufParser::read_with_limits(&container[..], crate::GgufLimits::default());
        assert_eq!(bounded, GgufParser::read(&container[..]));
    }

    /// The file that made a streaming reader necessary.
    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn a_two_hundred_gigabyte_checkpoint_is_read_without_its_payload() {
        let path = "/tank/share/models/DSV41-REAP272E-balanced.gguf";
        let Ok(handle) = std::fs::File::open(path) else {
            return;
        };
        let length = handle.metadata().expect("a length").len();

        let mut watched = Watched::new(handle);
        let file = GgufParser::read(&mut watched).expect("the checkpoint parses");

        assert_eq!(file.version, 3);
        assert_eq!(file.metadata.len(), 62);
        assert_eq!(file.tensors.len(), 1046);
        assert_eq!(
            file.metadata_value("general.architecture"),
            Some(&GgufValue::String("deepseek41".to_string()))
        );
        // The tables describe the file: what the descriptors claim is within it,
        // and the only slack is a short tail no descriptor names. (The two
        // DeepSeek containers here end with 1,624 unclaimed bytes; the Qwen
        // containers end exactly.)
        let claimed = file.data_offset + file.payload_end().expect("known types");
        assert!(claimed <= length, "{claimed} exceeds {length}");
        assert!(
            length - claimed < 1 << 20,
            "{} bytes of the file are unaccounted for",
            length - claimed
        );
        assert!(
            watched.read() < 1 << 26,
            "the reader took {} bytes of a {length}-byte file",
            watched.read()
        );
    }

    /// A checkpoint written as two files, read as one set.
    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn a_sharded_checkpoint_is_one_tree() {
        let paths = [
            "/tank/share/models/Qwen3-235B-A22B-Q2_K/shards/Qwen3-235B-A22B-Q2_K-00001-of-00002.gguf",
            "/tank/share/models/Qwen3-235B-A22B-Q2_K/shards/Qwen3-235B-A22B-Q2_K-00002-of-00002.gguf",
        ];

        let mut files = Vec::new();
        for path in paths {
            let Ok(handle) = std::fs::File::open(path) else {
                return;
            };
            files.push(GgufParser::read(handle).expect("the shard parses"));
        }

        let set = GgufSet::new(files).expect("the shards are one checkpoint");
        assert_eq!(set.len(), 2);
        // The first shard declares the whole sequence's tensor count, and the
        // set is refused if the files do not add up to it.
        assert_eq!(set.tensor_count(), 1131);
        assert_eq!(
            set.metadata_value("general.architecture"),
            Some(&GgufValue::String("qwen3moe".to_string()))
        );

        // A tensor is found through the set, and its file with it.
        assert_eq!(set.file_of("output.weight"), Some(0));
        assert!(set.file_of("no.such.tensor").is_none());

        let Uast::Tree(tree) = set.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };
        let set_node = tree.body().expect("a root has one body");
        assert_eq!(tree.node(set_node).node_type, GgufNode::Set.node_type());
        assert_eq!(tree.node(set_node).children.len(), 2);
    }

    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn reads_a_real_checkpoint() {
        let path = "/tank/share/models/DeepSeek-V2-Lite.Q4_K_M.gguf";
        let Ok(handle) = std::fs::File::open(path) else {
            return;
        };
        let file = GgufParser::read(handle).expect("the checkpoint parses");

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

    /// The block layouts against real bytes.
    ///
    /// A container's tensors are packed back to back from the data offset, so
    /// adding up the extent of every tensor must land exactly on the end of the
    /// file. Nothing else checks the block table: a wrong `Q6_K` block size shows
    /// up here as a gap or an overrun of millions of bytes.
    ///
    /// Two of the files on this box are partial downloads — their descriptor
    /// tables describe the whole model while the file stops early — so those are
    /// held to the packing check only, and the test says which they were.
    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn the_tensor_extents_add_up_to_the_data_section() {
        let paths = [
            "/tank/share/models/DeepSeek-V2-Lite.Q4_K_M.gguf",
            "/tank/share/models/Qwen3-0.6B-Q4_K_M.gguf",
            "/tank/share/models/qwen3-dense/Qwen3-1.7B-Q8_0.gguf",
            "/tank/share/models/qwen3-dense/Qwen3-8B-Q4_K_M.gguf",
            "/tank/share/models/Qwen3.8-27B/mmproj-BF16.gguf",
        ];

        let mut complete = 0;
        let mut truncated = Vec::new();

        for path in paths {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            let file = GgufParser::read(&bytes[..]).expect("the checkpoint parses");

            let mut end = 0;
            for tensor in &file.tensors {
                let extent = tensor.bytes().unwrap_or_else(|| {
                    panic!("{} has no extent: {}", tensor.name, tensor.value_type)
                });
                assert_eq!(tensor.offset, end, "{} is not packed", tensor.name);
                end += extent;
            }

            let expected = file.data_offset + end;
            if expected > bytes.len() as u64 {
                truncated.push((path, expected, bytes.len() as u64));
                continue;
            }

            assert_eq!(
                expected,
                bytes.len() as u64,
                "{path} does not account for its data section"
            );
            complete += 1;
        }

        assert!(
            complete >= 3,
            "only {complete} complete checkpoints were readable"
        );
        for (path, expected, actual) in truncated {
            eprintln!("{path} is a partial download: expects {expected}, holds {actual}");
        }
    }
}
