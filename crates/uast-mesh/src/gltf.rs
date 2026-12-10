//! glTF 2.0: a `.gltf` JSON document, or a GLB file of a header and chunks.

use uast_core::{
    AttributeKey, AttributeName, AttributeValue, MeshNode, NodeId, NodeType, Span, TokenKind, Tree,
    Uast,
};
use uast_json::JsonParser;

use crate::glb_chunk::Chunk;
use crate::gltf_reader::Reader;
use crate::{GlbChunkType, GltfDocument, GltfError, GltfIssue, MeshFormat, MeshLimits};

/// The four bytes a GLB file opens with.
pub(crate) const MAGIC: &[u8; 4] = b"glTF";

const HEADER: usize = 12;

/// Whether `bytes` open with the structure of a GLB file and not merely its
/// magic: version 2, a declared length the file holds, and a first chunk
/// tagged `JSON` that ends inside that length.
pub(crate) fn glb_header_matches(bytes: &[u8]) -> bool {
    if bytes.len() < HEADER + CHUNK_HEADER || !bytes.starts_with(MAGIC) || word(bytes, 4) != 2 {
        return false;
    }
    let declared = word(bytes, 8) as usize;
    let json = word(bytes, HEADER) as usize;
    declared <= bytes.len()
        && GlbChunkType::from_tag(word(bytes, HEADER + 4)) == GlbChunkType::Json
        && (HEADER + CHUNK_HEADER).saturating_add(json) <= declared
}
const CHUNK_HEADER: usize = 8;

fn text(key: impl AttributeName, value: impl Into<String>) -> (String, AttributeValue) {
    (
        key.attribute_name().to_owned(),
        AttributeValue::Text(value.into()),
    )
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// The JSON at `start..end` of `bytes`, as text and as a tree.
fn json(bytes: &[u8], start: usize, end: usize) -> Result<(&str, Tree), GltfError> {
    let text = std::str::from_utf8(&bytes[start..end]).map_err(|error| GltfError::Utf8 {
        offset: (start + error.valid_up_to()) as u64,
    })?;
    let Uast::Tree(tree) = JsonParser::parse(text).map_err(|error| GltfError::Json {
        base: start as u64,
        error,
    })?
    else {
        unreachable!("the JSON reader returns a tree");
    };
    Ok((text, tree))
}

/// Puts `body` under a root in glTF's language and gathers the document.
fn finish(
    mut reader: Reader<'_>,
    body: NodeId,
    length: usize,
    binary: bool,
) -> Result<GltfDocument, GltfError> {
    let root = reader.builder.push(
        NodeType::ROOT,
        span(0, length),
        vec![text(
            AttributeKey::Language,
            MeshFormat::Gltf.language().to_string(),
        )],
        &[body],
    )?;
    let tree = reader.builder.finish(root)?;
    Ok(GltfDocument {
        tree,
        binary,
        buffers: reader.buffers,
        buffer_views: reader.buffer_views,
        accessors: reader.accessors,
        primitives: reader.primitives,
        issues: reader.issues,
    })
}

/// Reads a `.gltf` document: the top-level object is the `Asset`.
pub(crate) fn read_text(bytes: &[u8], limits: MeshLimits) -> Result<GltfDocument, GltfError> {
    let (source, tree) = json(bytes, 0, bytes.len())?;
    let mut reader = Reader::new(source, &tree, 0, None, limits);
    reader.interpret(true)?;
    let body = reader.body()?;
    finish(reader, body, bytes.len(), false)
}

/// Reads a GLB file: a 12-byte header, a JSON chunk, an optional binary
/// chunk, and any chunks of other types, which are kept and not read.
pub(crate) fn read_binary(bytes: &[u8], limits: MeshLimits) -> Result<GltfDocument, GltfError> {
    if bytes.len() < HEADER {
        return Err(GltfError::Truncated {
            expected: HEADER as u64,
            actual: bytes.len() as u64,
        });
    }
    let version = word(bytes, 4);
    if version != 2 {
        return Err(GltfError::Unsupported {
            offset: 4,
            what: "a GLB version other than 2",
        });
    }
    let declared = word(bytes, 8) as usize;
    if declared > bytes.len() {
        return Err(GltfError::Truncated {
            expected: declared as u64,
            actual: bytes.len() as u64,
        });
    }
    let mut issues = Vec::new();
    if declared != bytes.len() {
        issues.push(GltfIssue::GlbLength {
            declared: declared as u64,
            actual: bytes.len() as u64,
        });
    }
    let end = declared.max(HEADER);

    let mut chunks = Vec::new();
    let mut at = HEADER;
    while at < end {
        if at + CHUNK_HEADER > end {
            return Err(GltfError::Truncated {
                expected: (at + CHUNK_HEADER) as u64,
                actual: end as u64,
            });
        }
        let length = word(bytes, at) as usize;
        let data = at + CHUNK_HEADER;
        let Some(stop) = data.checked_add(length).filter(|&stop| stop <= end) else {
            return Err(GltfError::Truncated {
                expected: (data as u64).saturating_add(length as u64),
                actual: end as u64,
            });
        };
        if !length.is_multiple_of(4) {
            issues.push(GltfIssue::UnalignedChunk { offset: at as u64 });
        }
        chunks.push(Chunk {
            start: at,
            data,
            end: stop,
            kind: GlbChunkType::from_tag(word(bytes, at + 4)),
        });
        at = stop;
    }
    let Some(first) = chunks
        .first()
        .filter(|chunk| chunk.kind == GlbChunkType::Json)
    else {
        return Err(GltfError::Shape {
            offset: HEADER as u64,
            expected: "a JSON chunk",
        });
    };
    let bin = chunks
        .get(1)
        .filter(|chunk| chunk.kind == GlbChunkType::Bin)
        .map(|chunk| &bytes[chunk.data..chunk.end]);

    let (source, tree) = json(bytes, first.data, first.end)?;
    let mut reader = Reader::new(source, &tree, first.data as u64, bin, limits);
    reader.issues = issues;
    reader.interpret(false)?;

    let mut children = Vec::new();
    let leaf = |reader: &mut Reader<'_>,
                kind: TokenKind,
                start: usize,
                stop: usize,
                mut attributes: Vec<(String, AttributeValue)>|
     -> Result<NodeId, GltfError> {
        attributes.push(text("kind", kind.as_str()));
        Ok(reader
            .builder
            .push_leaf(NodeType::TOKEN, span(start, stop), attributes)?)
    };

    let header = vec![
        leaf(
            &mut reader,
            TokenKind::Word,
            0,
            4,
            vec![text("role", "magic")],
        )?,
        leaf(
            &mut reader,
            TokenKind::Number,
            4,
            8,
            vec![text("value", version.to_string()), text("role", "version")],
        )?,
        leaf(
            &mut reader,
            TokenKind::Number,
            8,
            HEADER,
            vec![text("value", declared.to_string()), text("role", "length")],
        )?,
    ];
    children.push(reader.builder.push(
        MeshNode::Header.node_type(),
        span(0, HEADER),
        Vec::new(),
        &header,
    )?);

    for chunk in &chunks {
        let mut parts = vec![
            leaf(
                &mut reader,
                TokenKind::Number,
                chunk.start,
                chunk.start + 4,
                vec![
                    text("value", (chunk.end - chunk.data).to_string()),
                    text("role", "length"),
                ],
            )?,
            leaf(
                &mut reader,
                TokenKind::Word,
                chunk.start + 4,
                chunk.data,
                vec![text("role", "type")],
            )?,
        ];
        if chunk.start == first.start {
            parts.push(reader.body()?);
        } else if chunk.data < chunk.end {
            parts.push(leaf(
                &mut reader,
                TokenKind::Other,
                chunk.data,
                chunk.end,
                vec![text("role", "data")],
            )?);
        }
        children.push(reader.builder.push(
            MeshNode::Chunk.node_type(),
            span(chunk.start, chunk.end),
            vec![text("chunk_type", chunk.kind.name())],
            &parts,
        )?);
    }
    if end < bytes.len() {
        children.push(leaf(
            &mut reader,
            TokenKind::Other,
            end,
            bytes.len(),
            vec![text("role", "trailing")],
        )?);
    }
    let asset = reader.builder.push(
        MeshNode::Asset.node_type(),
        span(0, bytes.len()),
        vec![
            ("binary".to_string(), AttributeValue::Flag(true)),
            text(AttributeKey::ByteOrder, uast_core::ByteOrder::Little.name()),
            (
                "length_ok".to_string(),
                AttributeValue::Flag(declared == bytes.len()),
            ),
        ],
        &children,
    )?;
    finish(reader, asset, bytes.len(), true)
}
