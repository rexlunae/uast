use std::io::{Read, Seek, SeekFrom};

use serde::{Deserialize, Serialize};

use crate::safetensors_header::Header;
use crate::{SafetensorsDtype, SafetensorsError, SafetensorsFile, SafetensorsTensor};

/// The largest header this reader will allocate for.
///
/// The biggest header in the checkpoints here describes 1,329 tensors in 146 KB,
/// so 64 MiB is four hundred times the largest real header — far past any file
/// that would parse, and small enough that an untrusted stream cannot make the
/// reader hold a gigabyte before the JSON is even looked at.
const MAX_HEADER_BYTES: u64 = 1 << 26;

/// A reader for the safetensors container the sharded checkpoints are written in.
///
/// The container opens with the little-endian length of its JSON header, holds
/// the header, and then holds the payload the header's descriptors address. The
/// reader stops at the payload: the header is what a tree holds.
///
/// It reads a *stream*, and a seekable one: the descriptors are validated against
/// the length of the payload, so the reader asks the stream where it ends rather
/// than holding the bytes to find out. Opening the 52 GB shards parses their
/// headers and touches no payload, and a cursor over bytes in memory works the
/// same way.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetensorsParser;

impl SafetensorsParser {
    /// Reads a container from a seekable stream.
    pub fn read<R: Read + Seek>(mut reader: R) -> Result<SafetensorsFile, SafetensorsError> {
        // A stream may stand at the start of an embedded container rather than at
        // byte zero of the file it lives in, so the header is found from where the
        // stream is, and every offset the reader reports stays absolute.
        let start = reader.stream_position().map_err(io)?;

        let mut length_bytes = [0u8; 8];
        read_exact(&mut reader, &mut length_bytes)?;
        let length = u64::from_le_bytes(length_bytes);

        if length > MAX_HEADER_BYTES {
            return Err(SafetensorsError::Oversized {
                what: "header",
                declared: length,
                limit: MAX_HEADER_BYTES,
            });
        }

        // Where the payload begins, against the end of the stream: a header that
        // does not fit is a truncated file, and the descriptors are checked
        // against a payload length that only the end of the stream knows.
        let header_start = start.checked_add(8).ok_or(SafetensorsError::Truncated)?;
        let data_offset = header_start
            .checked_add(length)
            .ok_or(SafetensorsError::Truncated)?;
        let total = reader.seek(SeekFrom::End(0)).map_err(io)?;
        if data_offset > total {
            return Err(SafetensorsError::Truncated);
        }

        reader.seek(SeekFrom::Start(header_start)).map_err(io)?;
        let length = usize::try_from(length).map_err(|_| SafetensorsError::Truncated)?;
        let mut header = vec![0u8; length];
        read_exact(&mut reader, &mut header)?;

        let header = std::str::from_utf8(&header).map_err(|_| SafetensorsError::NotUtf8)?;
        let header: Header =
            serde_json::from_str(header).map_err(|error| SafetensorsError::Header {
                message: error.to_string(),
            })?;

        // The header's ranges are relative to the payload, and a tree says where
        // a tensor's bytes are in the file, so the base is added once here.
        let payload = total - data_offset;
        let mut tensors = Vec::with_capacity(header.tensors.len());
        let mut names = std::collections::HashSet::new();
        for raw in header.tensors {
            // One name, one tensor: two descriptors under one name would give a
            // reader two answers to "where is this weight".
            if !names.insert(raw.name.clone()) {
                return Err(SafetensorsError::DuplicateName { name: raw.name });
            }

            let (begin, end) = raw.offsets;
            if end < begin {
                return Err(SafetensorsError::ReversedRange { name: raw.name });
            }
            if end > payload {
                return Err(SafetensorsError::OutOfBounds {
                    name: raw.name,
                    end,
                    payload,
                });
            }

            tensors.push(SafetensorsTensor::new(
                raw.name,
                SafetensorsDtype::from_name(&raw.dtype),
                raw.shape,
                data_offset + begin,
                data_offset + end,
            ));
        }

        check_payload_is_covered(&tensors, data_offset, payload)?;

        Ok(SafetensorsFile {
            header_bytes: length as u64,
            data_offset,
            metadata: header.metadata.0,
            tensors,
        })
    }
}

/// A stream that failed for a reason that is not its end.
fn io(error: std::io::Error) -> SafetensorsError {
    SafetensorsError::Io {
        message: error.to_string(),
    }
}

/// Reads exactly this many bytes, reporting the end of the stream as truncation.
fn read_exact<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<(), SafetensorsError> {
    reader.read_exact(buf).map_err(|error| {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            SafetensorsError::Truncated
        } else {
            io(error)
        }
    })
}

/// Whether the tensor ranges tile the payload, which is what the format says.
///
/// The payload is the bytes after the header, and the descriptors are the only
/// thing that says what is in it: two tensors claiming the same bytes, or bytes
/// that no tensor claims, mean the header does not describe the file. The walk is
/// over a sorted copy, so the tensors the reader returns keep the header's order.
///
/// An empty payload needs no descriptors; a file with no tensors and no payload is
/// a legal safetensors file.
fn check_payload_is_covered(
    tensors: &[SafetensorsTensor],
    data_offset: u64,
    payload: u64,
) -> Result<(), SafetensorsError> {
    let mut ranges: Vec<(u64, u64, &str)> = tensors
        .iter()
        .map(|tensor| (tensor.begin, tensor.end, tensor.name.as_str()))
        .collect();
    ranges.sort_unstable();

    let mut end = data_offset;
    for (begin, tensor_end, name) in ranges {
        if begin < end {
            return Err(SafetensorsError::Overlap {
                name: name.to_string(),
                begin,
                end,
            });
        }
        if begin > end {
            // The bytes between the running end and this tensor's start belong to
            // no tensor: an unclaimed range, so it is reported low to high.
            return Err(SafetensorsError::Gap {
                begin: end,
                end: begin,
            });
        }
        end = tensor_end;
    }

    if end != data_offset + payload {
        return Err(SafetensorsError::Gap {
            begin: end,
            end: data_offset + payload,
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::SafetensorsParser;
    use crate::SafetensorsError;
    use crate::safetensors_watched::Watched;
    use std::io::Cursor;
    use uast_core::{AttributeValue, DialectId, LanguageBearing, NodeType, SafetensorsNode, Uast};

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
        let file = SafetensorsParser::read(Cursor::new(&bytes)).expect("a container parses");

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
        let file = SafetensorsParser::read(Cursor::new(&bytes)).expect("a container parses");
        let Uast::Tree(tree) = file.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        let root = tree.node(tree.root());
        assert_eq!(root.node_type, NodeType::ROOT);
        // A container names no language; `Root.language` defaults to `und`.
        assert_eq!(root.attribute(uast_core::AttributeKey::Language), None);

        // The root says `und`, so the dialect comes from the body.
        assert_eq!(
            tree.dialect().expect("a dialect"),
            Some(DialectId::SAFETENSORS)
        );
        assert_eq!(
            tree.grammar().expect("a grammar"),
            Some(DialectId::SAFETENSORS)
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
            SafetensorsParser::read(std::io::Cursor::new(b"short")),
            Err(SafetensorsError::Truncated)
        );

        // A header length past the end of the file.
        let mut bytes = (500u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(b"{}");
        assert_eq!(
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::Truncated)
        );

        // A header that is not a header.
        let bytes = container("[]", 0);
        assert!(matches!(
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::Header { .. })
        ));

        // A tensor that runs past the payload.
        let bytes = container(
            r#"{"w": {"dtype": "F32", "shape": [4], "data_offsets": [0, 16]}}"#,
            8,
        );
        assert_eq!(
            SafetensorsParser::read(Cursor::new(&bytes)),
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
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::ReversedRange {
                name: "w".to_string()
            })
        );
    }

    #[test]
    fn a_header_descriptor_without_a_shape_is_refused() {
        let header = r#"{"a": {"dtype": "F32", "data_offsets": [0, 4]}}"#;
        let bytes = container(header, 4);

        assert!(
            matches!(
                SafetensorsParser::read(Cursor::new(&bytes)),
                Err(SafetensorsError::Header { .. })
            ),
            "a descriptor that declares no shape is not a scalar"
        );
    }

    #[test]
    fn a_repeated_tensor_name_is_refused() {
        // Two descriptors under one name, each claiming its own bytes: the
        // coverage rule is satisfied and the naming is not.
        let header = r#"{"w": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]},
                         "w": {"dtype": "F32", "shape": [1], "data_offsets": [4, 8]}}"#;
        let bytes = container(header, 8);

        assert_eq!(
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::DuplicateName {
                name: "w".to_string()
            })
        );
    }

    #[test]
    fn two_tensors_cannot_claim_the_same_bytes() {
        let header = r#"{"a": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]},
                         "b": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]}}"#;
        let bytes = container(header, 4);
        let base = 8 + header.len() as u64;

        assert_eq!(
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::Overlap {
                name: "b".to_string(),
                begin: base,
                end: base + 4
            })
        );
    }

    #[test]
    fn the_payload_cannot_hold_bytes_no_tensor_claims() {
        // A hole between two tensors.
        let header = r#"{"a": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]},
                         "b": {"dtype": "F32", "shape": [1], "data_offsets": [8, 12]}}"#;
        let bytes = container(header, 12);
        let base = 8 + header.len() as u64;
        assert_eq!(
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::Gap {
                begin: base + 4,
                end: base + 8
            })
        );

        // A tail after the last tensor.
        let header = r#"{"a": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]}}"#;
        let bytes = container(header, 8);
        let base = 8 + header.len() as u64;
        assert_eq!(
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::Gap {
                begin: base + 4,
                end: base + 8
            })
        );
    }

    #[test]
    fn a_checkpoint_of_no_tensors_is_still_a_checkpoint() {
        let bytes = container("{}", 0);
        let file = SafetensorsParser::read(Cursor::new(&bytes)).expect("an empty header parses");

        assert!(file.tensors.is_empty());
        assert_eq!(file.payload_bytes(), 0);
    }

    #[test]
    fn the_payload_is_never_read() {
        let bytes = container(HEADER, 68);
        let file = SafetensorsParser::read(Cursor::new(&bytes)).expect("a container parses");

        // The same container, handed over as a stream that dies at the payload.
        let watched = Watched::new(Cursor::new(&bytes), file.data_offset);
        let file = SafetensorsParser::read(watched).expect("the header parses on its own");
        assert_eq!(file.tensors.len(), 2);
    }

    #[test]
    fn a_header_longer_than_the_bound_is_refused() {
        // 128 MiB of declared header, past the 64 MiB the reader will allocate,
        // and a file of ten bytes.
        let mut bytes = (128u64 << 20).to_le_bytes().to_vec();
        bytes.extend_from_slice(b"{}");

        assert!(matches!(
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::Oversized { what: "header", .. })
        ));
    }

    #[test]
    fn a_stream_standing_inside_a_file_reads_the_container_it_holds() {
        // Four bytes of something else, then a whole container.
        let mut bytes = b"PRE!".to_vec();
        bytes.extend_from_slice(&container(HEADER, 68));

        let mut cursor = Cursor::new(&bytes[..]);
        cursor.set_position(4);
        let file = SafetensorsParser::read(cursor).expect("the embedded container parses");

        // The length came from the stream's position, not from byte zero, and
        // the offsets it reports are absolute positions in the outer file.
        assert_eq!(file.header_bytes, HEADER.len() as u64);
        assert_eq!(file.data_offset, 4 + 8 + HEADER.len() as u64);
        assert_eq!(file.payload_bytes(), 68);
        let weight = file.tensor("blk.0.weight").expect("the weight");
        assert_eq!(weight.begin, file.data_offset);
        assert_eq!(weight.end, file.data_offset + 64);
    }

    #[test]
    fn a_stream_that_ends_inside_the_header_is_truncated() {
        // The header declares 64 bytes; the stream holds four.
        let mut bytes = 64u64.to_le_bytes().to_vec();
        bytes.extend_from_slice(b"{}");

        assert_eq!(
            SafetensorsParser::read(Cursor::new(&bytes)),
            Err(SafetensorsError::Truncated)
        );
    }

    /// The header of a real shard, which is where the dtypes and the ranges are.
    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn a_real_shard_is_one_tree() {
        let path = "/tank/share/models/DS41-mini/model-00001-of-00035.safetensors";
        let Ok(handle) = std::fs::File::open(path) else {
            return;
        };
        let length = handle.metadata().expect("a length").len();
        let file = SafetensorsParser::read(handle).expect("the shard parses");

        assert_eq!(file.metadata_value("format"), Some("pt"));
        assert_eq!(file.tensors.len(), 1329);
        // Every tensor is inside the payload, and the payload is the file.
        for tensor in &file.tensors {
            assert!(tensor.end <= length, "{} escapes", tensor.name);
            assert!(tensor.begin >= file.data_offset);
        }
        assert_eq!(
            file.data_offset + file.payload_bytes(),
            length,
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
