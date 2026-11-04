//! A reader for the safetensors container.

use serde::{Deserialize, Serialize};

use crate::safetensors_header::Header;
use crate::{SafetensorsDtype, SafetensorsError, SafetensorsFile, SafetensorsTensor};

/// A reader for the safetensors container the sharded checkpoints are written in.
///
/// The container opens with the little-endian length of its JSON header, holds
/// the header, and then holds the payload the header's descriptors address. The
/// reader stops at the payload: the header is what a tree holds.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetensorsParser;

impl SafetensorsParser {
    /// Reads a container from its bytes.
    pub fn parse(bytes: &[u8]) -> Result<SafetensorsFile, SafetensorsError> {
        let length = bytes
            .get(..8)
            .and_then(|head| head.try_into().ok())
            .map(u64::from_le_bytes)
            .ok_or(SafetensorsError::Truncated)?;

        let data_offset = 8u64
            .checked_add(length)
            .ok_or(SafetensorsError::Truncated)?;
        if data_offset > bytes.len() as u64 {
            return Err(SafetensorsError::Truncated);
        }

        let header = std::str::from_utf8(&bytes[8..data_offset as usize])
            .map_err(|_| SafetensorsError::NotUtf8)?;
        let header: Header =
            serde_json::from_str(header).map_err(|error| SafetensorsError::Header {
                message: error.to_string(),
            })?;

        // The header's ranges are relative to the payload, and a tree says where
        // a tensor's bytes are in the file, so the base is added once here.
        let payload = bytes.len() as u64 - data_offset;
        let mut tensors = Vec::with_capacity(header.tensors.len());
        for raw in header.tensors {
            if raw.end < raw.begin {
                return Err(SafetensorsError::ReversedRange { name: raw.name });
            }
            if raw.end > payload {
                return Err(SafetensorsError::OutOfBounds {
                    name: raw.name,
                    end: raw.end,
                    payload,
                });
            }

            tensors.push(SafetensorsTensor::new(
                raw.name,
                SafetensorsDtype::from_name(&raw.dtype),
                raw.shape,
                data_offset + raw.begin,
                data_offset + raw.end,
            ));
        }

        Ok(SafetensorsFile {
            header_bytes: length,
            data_offset,
            metadata: header.metadata,
            tensors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::SafetensorsParser;
    use crate::SafetensorsError;
    use uast_core::{AttributeValue, NodeType, SafetensorsNode, Uast};

    /// A container: the header length, the header, and a payload of `payload`
    /// zero bytes.
    fn container(header: &str, payload: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(header.len() as u64).to_le_bytes());
        bytes.extend_from_slice(header.as_bytes());
        bytes.resize(bytes.len() + payload, 0);
        bytes
    }

    const HEADER: &str = r#"{"__metadata__": {"format": "pt"},
        "blk.0.weight": {"dtype": "BF16", "shape": [4, 8], "data_offsets": [0, 64]},
        "blk.0.scale": {"dtype": "F8_E8M0", "shape": [4], "data_offsets": [64, 68]}}"#;

    #[test]
    fn reads_the_header_the_container_declares() {
        let bytes = container(HEADER, 68);
        let file = SafetensorsParser::parse(&bytes).expect("a container parses");

        assert_eq!(file.header_bytes, HEADER.len() as u64);
        assert_eq!(file.data_offset, 8 + HEADER.len() as u64);
        assert_eq!(file.metadata_value("format"), Some("pt"));
        assert_eq!(file.tensors.len(), 2);
        assert_eq!(file.payload_bytes(), 68);

        let weight = file.tensor("blk.0.weight").expect("the weight");
        assert_eq!(weight.dtype.name(), "BF16");
        assert_eq!(weight.shape, vec![4, 8]);
        // The header's ranges are payload-relative; the file's are absolute.
        assert_eq!(weight.begin, file.data_offset);
        assert_eq!(weight.end, file.data_offset + 64);
        assert_eq!(weight.bytes(), 64);
        assert_eq!(weight.is_size_consistent(), Some(true));
    }

    #[test]
    fn the_container_becomes_a_tree_that_can_slice_the_payload() {
        let bytes = container(HEADER, 68);
        let file = SafetensorsParser::parse(&bytes).expect("a container parses");
        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        let root = tree.node(tree.root());
        assert_eq!(root.node_type, NodeType::ROOT);
        assert_eq!(
            root.attribute("language"),
            Some(&AttributeValue::Text("und".to_string()))
        );

        let checkpoint = tree.body().expect("a root has one body");
        assert_eq!(
            tree.node(checkpoint).node_type,
            SafetensorsNode::Checkpoint.node_type()
        );
        // The header, the one metadata entry and the two tensors.
        assert_eq!(tree.node(checkpoint).children.len(), 4);

        let header = tree.node(checkpoint).children[0];
        assert_eq!(
            tree.node(header).node_type,
            SafetensorsNode::Header.node_type()
        );
        assert_eq!(
            tree.node(header).attribute("header_bytes"),
            Some(&AttributeValue::Integer(HEADER.len() as i64))
        );

        let metadata = tree.node(checkpoint).children[1];
        assert_eq!(
            tree.node(metadata).attribute("value"),
            Some(&AttributeValue::Text("pt".to_string()))
        );

        let weight = tree.node(checkpoint).children[2];
        assert_eq!(
            tree.node(weight).node_type,
            SafetensorsNode::Tensor.node_type()
        );
        assert_eq!(
            tree.node(weight).attribute("dtype"),
            Some(&AttributeValue::Text("BF16".to_string()))
        );

        // A tree-only reader locates the tensor's bytes: the weight starts at the
        // payload and the scale ends it, so the two tile the payload exactly.
        let begin = match tree.node(weight).attribute("begin") {
            Some(AttributeValue::Integer(begin)) => *begin as usize,
            other => panic!("expected an integer begin, got {other:?}"),
        };
        assert_eq!(begin, file.data_offset as usize);

        let scale = tree.node(checkpoint).children[3];
        let end = match tree.node(scale).attribute("end") {
            Some(AttributeValue::Integer(end)) => *end as usize,
            other => panic!("expected an integer end, got {other:?}"),
        };
        assert_eq!(end, bytes.len());
    }

    #[test]
    fn a_file_that_is_not_a_container_is_refused() {
        assert_eq!(
            SafetensorsParser::parse(b"short"),
            Err(SafetensorsError::Truncated)
        );

        // A header length past the end of the file.
        let mut bytes = (500u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(b"{}");
        assert_eq!(
            SafetensorsParser::parse(&bytes),
            Err(SafetensorsError::Truncated)
        );

        // A header that is not a header.
        let bytes = container("[]", 0);
        assert!(matches!(
            SafetensorsParser::parse(&bytes),
            Err(SafetensorsError::Header { .. })
        ));

        // A tensor that runs past the payload.
        let bytes = container(
            r#"{"w": {"dtype": "F32", "shape": [4], "data_offsets": [0, 16]}}"#,
            8,
        );
        assert_eq!(
            SafetensorsParser::parse(&bytes),
            Err(SafetensorsError::OutOfBounds {
                name: "w".to_string(),
                end: 16,
                payload: 8
            })
        );

        // A tensor whose range ends before it begins.
        let bytes = container(
            r#"{"w": {"dtype": "F32", "shape": [4], "data_offsets": [8, 4]}}"#,
            16,
        );
        assert_eq!(
            SafetensorsParser::parse(&bytes),
            Err(SafetensorsError::ReversedRange {
                name: "w".to_string()
            })
        );
    }

    /// The header of a real shard, which is where the dtypes and the ranges are.
    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn a_real_shard_is_one_tree() {
        let path = "/tank/share/models/DS41-mini/model-00001-of-00035.safetensors";
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let file = SafetensorsParser::parse(&bytes).expect("the shard parses");

        assert_eq!(file.metadata_value("format"), Some("pt"));
        assert_eq!(file.tensors.len(), 1329);
        // Every tensor is inside the payload, and the payload is the file.
        for tensor in &file.tensors {
            assert!(tensor.end <= bytes.len() as u64, "{} escapes", tensor.name);
            assert!(tensor.begin >= file.data_offset);
        }
        assert_eq!(
            file.data_offset + file.payload_bytes(),
            bytes.len() as u64,
            "the coverage of the payload is not the file"
        );

        // The dtypes the shard actually declares, read as names.
        let dtypes: std::collections::BTreeSet<&str> =
            file.tensors.iter().map(|t| t.dtype.name()).collect();
        assert!(dtypes.contains("BF16"), "{dtypes:?}");
        assert!(dtypes.contains("F8_E8M0"), "{dtypes:?}");
        assert!(dtypes.contains("I8"), "{dtypes:?}");

        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };
        let checkpoint = tree.body().expect("a body");
        assert_eq!(
            tree.node(checkpoint).children.len(),
            file.tensors.len() + 2,
            "the header, the metadata entry and one node per tensor"
        );
    }
}
