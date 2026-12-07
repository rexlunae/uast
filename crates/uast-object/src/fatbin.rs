//! A CUDA fat binary read into an `Archive` of the cubins and PTX texts it holds.

use object::FileKind;
use uast_asm::AssemblyReader;
use uast_core::{
    AssemblySyntax, AttributeKey, AttributeValue, ByteOrder, InstructionSet, NodeId, ObjectNode,
    Span, TreeBuilder,
};
use uast_machine::MachineCodeError;

use crate::ObjectError;
use crate::image_reading::image_into;

/// The first word of each container in a fat binary, little-endian.
const MAGIC: u32 = 0xBA55_ED50;
/// The bytes of a container's header: the magic, a version, the header's size and the
/// size of the entries after it.
const CONTAINER_HEADER: usize = 16;
/// The bytes of an entry's header that are read; an entry may have a longer one.
const ENTRY_HEADER: usize = 64;

const KIND_PTX: u16 = 1;
const KIND_CUBIN: u16 = 2;
const FLAG_64BIT: u64 = 0x1;
const FLAG_DEBUG: u64 = 0x2;
const FLAG_COMPRESSED: u64 = 0x2000;

/// Whether `bytes` open with a fat binary's container header.
pub(crate) fn is_fatbin(bytes: &[u8]) -> bool {
    bytes
        .get(..4)
        .and_then(|magic| ByteOrder::Little.read_u32(magic))
        == Some(MAGIC)
}

/// Reads the fat binary `bytes`, which sit at `base` in the builder's source, into an
/// `Archive { kind: fatbin }` of one `Member` per entry.
///
/// A fat binary is one container or several back to back (a host executable's
/// `.nv_fatbin` section collects one per translation unit), read until the bytes end or
/// stop opening with the magic, as alignment padding does. Each entry is a member
/// stating its `kind` (`cubin` or `ptx`), the `processor` it was built for, its address
/// `bits`, and `compressed` or `debug` where its flags say so; it holds the `Image` of
/// a cubin or the `Program` of a PTX text, unless it is compressed, which leaves it as
/// bytes.
pub(crate) fn fatbin_into(
    builder: &mut TreeBuilder,
    bytes: &[u8],
    base: usize,
) -> Result<NodeId, ObjectError> {
    let malformed = |what: &str| ObjectError::Format(format!("fatbin: {what}"));
    let mut members = Vec::new();
    let mut position = 0;
    while is_fatbin(&bytes[position..]) {
        let header = bytes
            .get(position..position + CONTAINER_HEADER)
            .ok_or_else(|| malformed("a container header past the end of its bytes"))?;
        let header_size = usize::from(u16_at(header, 6));
        let size =
            usize::try_from(u64_at(header, 8)).map_err(|_| malformed("a size past memory"))?;
        let start = position + header_size;
        let end = start
            .checked_add(size)
            .filter(|&end| header_size >= CONTAINER_HEADER && end <= bytes.len())
            .ok_or_else(|| malformed("a container past the end of its bytes"))?;
        let mut at = start;
        while at < end {
            let (member, next) = entry_into(builder, &bytes[..end], at, base)?;
            members.push(member);
            at = next;
        }
        position = end;
    }
    if position == 0 {
        return Err(malformed("no container"));
    }
    let attributes = vec![("kind".to_string(), text("fatbin"))];
    let span = Span {
        start: base as u64,
        end: (base + bytes.len()) as u64,
    };
    Ok(builder.push(ObjectNode::Archive.node_type(), span, attributes, &members)?)
}

/// The entry at `at` in `bytes`, as a member, and where the next entry starts.
fn entry_into(
    builder: &mut TreeBuilder,
    bytes: &[u8],
    at: usize,
    base: usize,
) -> Result<(NodeId, usize), ObjectError> {
    let malformed = |what: &str| ObjectError::Format(format!("fatbin: {what}"));
    let header = bytes
        .get(at..at + ENTRY_HEADER)
        .ok_or_else(|| malformed("an entry header past the end of its container"))?;
    let kind = u16_at(header, 0);
    let header_size = u32_at(header, 4) as usize;
    let size = usize::try_from(u64_at(header, 8)).map_err(|_| malformed("a size past memory"))?;
    let arch = u32_at(header, 28);
    let name_offset = u32_at(header, 32) as usize;
    let name_length = u32_at(header, 36) as usize;
    let flags = u64_at(header, 40);
    let start = at + header_size;
    let end = start
        .checked_add(size)
        .filter(|&end| header_size >= ENTRY_HEADER && end <= bytes.len())
        .ok_or_else(|| malformed("an entry past the end of its container"))?;
    let payload = &bytes[start..end];

    let mut attributes = vec![(
        "kind".to_string(),
        text(match kind {
            KIND_PTX => "ptx",
            KIND_CUBIN => "cubin",
            _ => "unknown",
        }),
    )];
    if name_offset != 0
        && let Some(name) = bytes.get(at + name_offset..at + name_offset + name_length)
    {
        let name = String::from_utf8_lossy(name);
        attributes.push(("name".to_string(), text(name.trim_end_matches('\0'))));
    }
    if arch != 0 {
        attributes.push(("processor".to_string(), text(&format!("sm_{arch}"))));
    }
    let bits = if flags & FLAG_64BIT != 0 { 64 } else { 32 };
    attributes.push(("bits".to_string(), AttributeValue::Integer(bits)));
    let compressed = flags & FLAG_COMPRESSED != 0;
    if compressed {
        attributes.push(("compressed".to_string(), AttributeValue::Flag(true)));
    }
    if flags & FLAG_DEBUG != 0 {
        attributes.push(("debug".to_string(), AttributeValue::Flag(true)));
    }

    let mut children = Vec::new();
    if !compressed {
        match kind {
            KIND_CUBIN => {
                if let Ok(file_kind) = FileKind::parse(payload)
                    && matches!(file_kind, FileKind::Elf32 | FileKind::Elf64)
                {
                    children.push(image_into(builder, payload, file_kind, base + start, true)?);
                }
            }
            KIND_PTX => {
                // The text ends at its terminating NUL; the rest is padding.
                let length = payload
                    .iter()
                    .position(|&byte| byte == 0)
                    .unwrap_or(payload.len());
                if let Ok(source) = std::str::from_utf8(&payload[..length]) {
                    children.push(ptx_into(builder, source, base + start)?);
                }
            }
            _ => {}
        }
    }
    let span = Span {
        start: (base + at) as u64,
        end: (base + end) as u64,
    };
    let member = builder.push(ObjectNode::Member.node_type(), span, attributes, &children)?;
    Ok((member, end))
}

/// A PTX text at `offset` in the builder's source, as the assembly reader reads it.
fn ptx_into(builder: &mut TreeBuilder, source: &str, offset: usize) -> Result<NodeId, ObjectError> {
    let tree = AssemblyReader::new(InstructionSet::PTX, AssemblySyntax::Gnu)
        .read(source)
        .map_err(MachineCodeError::from)?;
    let program = tree
        .body()
        .ok_or_else(|| ObjectError::Format("fatbin: a PTX text with no program".to_string()))?;
    let language = vec![(AttributeKey::Language.into(), text("code:machine"))];
    Ok(builder.graft(&tree, program, offset as u64, language)?)
}

fn text(value: &str) -> AttributeValue {
    AttributeValue::Text(value.to_string())
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or_default())
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap_or_default())
}
