use object::FileKind;
use object::read::archive::ArchiveFile;
use object::read::macho::{FatArch, MachOFatFile32, MachOFatFile64};
use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeKey, AttributeValue, NodeId, NodeType, ObjectNode, Span, Tree, TreeBuilder, Uast,
};

use crate::ObjectError;
use crate::fatbin::{fatbin_into, is_fatbin};
use crate::image_reading::image_into;

/// A reader for executables, shared libraries, object files and static libraries.
///
/// One object file reads as
///
/// ```text
/// Root { language: code:elf | code:pe | code:coff | code:mach-o | code:xcoff }
/// └─ Image { kind, isa?, bits, byte_order, entry? }
///    ├─ Header { machine, flags? }
///    ├─ Segment { name?, address, size } …
///    ├─ Section { name, kind, address, size }
///    │  ├─ Program { language: code:machine, isa, … }   (code, per run)
///    │  ├─ Data { address }                              (data among code)
///    │  └─ Relocation { offset, kind, type?, symbol | section, addend? } …
///    ├─ Relocation { address, kind, type?, symbol?, addend? } …   (the loader's)
///    └─ Symbol { name, table, address?, size?, kind, binding, section? } …
/// ```
///
/// Each node spans its bytes in the file where it has any, so a code section's
/// `Program` spans exactly the instructions it holds. A section of code is decoded by
/// [`uast_machine::MachineReader`] in the instruction set the header names, labelled
/// with the symbols defined in it; Arm mapping symbols (`$a`, `$t`, `$x`, `$d`) split
/// it into Arm, Thumb and data runs instead of naming anything.
///
/// A stripped executable or library keeps its imports and exports in the dynamic symbol
/// table alone, so those symbols are read too (`table: dynamic`) where the symbol table
/// does not already name them, and label code all the same.
///
/// A static library (`code:ar`) and a Mach-O universal binary (`code:mach-o`) are an
/// `Archive` of `Member`s, each holding the `Image` it contains, which states its own
/// language when the archive's differs.
///
/// A cubin is an ELF image for `EM_CUDA`: the image names the GPU generation its
/// `e_flags` give as `processor` (`sm_70`, `sm_90a`), and each kernel's code section
/// holds a `Program` of that generation's SASS instruction words, read by
/// [`uast_machine::SassReader`]. A CUDA fat binary (`code:fatbin`), on its own or as a
/// host executable's `.nv_fatbin` section, is an `Archive { kind: fatbin }` of one
/// `Member { kind: cubin | ptx, processor, bits, compressed?, debug? }` per entry,
/// holding the cubin's `Image` or the PTX text's `Program` unless it is compressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectReader;

impl ObjectReader {
    /// A reader.
    pub const fn new() -> Self {
        Self
    }

    /// Reads `bytes` into a tree.
    pub fn read(&self, bytes: &[u8]) -> Result<Tree, ObjectError> {
        let mut builder = TreeBuilder::new();
        let (language, body) = if is_fatbin(bytes) {
            ("fatbin", fatbin_into(&mut builder, bytes, 0)?)
        } else {
            Self::file_into(&mut builder, bytes)?
        };
        let attributes = vec![(
            AttributeKey::Language.into(),
            AttributeValue::Text(format!("code:{language}")),
        )];
        let whole = Span {
            start: 0,
            end: bytes.len() as u64,
        };
        let root = builder.push(NodeType::ROOT, whole, attributes, &[body])?;
        Ok(builder.finish(root)?)
    }

    /// Reads a file the `object` crate knows into `builder`: an archive, a universal
    /// binary or one image, with its grammar name.
    fn file_into(
        builder: &mut TreeBuilder,
        bytes: &[u8],
    ) -> Result<(&'static str, NodeId), ObjectError> {
        let kind = FileKind::parse(bytes)?;
        Ok(match kind {
            FileKind::Archive => ("ar", archive_into(builder, bytes)?),
            FileKind::MachOFat32 => {
                let fat = MachOFatFile32::parse(bytes)?;
                ("mach-o", universal_into(builder, bytes, fat.arches())?)
            }
            FileKind::MachOFat64 => {
                let fat = MachOFatFile64::parse(bytes)?;
                ("mach-o", universal_into(builder, bytes, fat.arches())?)
            }
            _ => {
                let language = format_name(kind)
                    .ok_or_else(|| ObjectError::Format(format!("{kind:?} is not read here")))?;
                (language, image_into(builder, bytes, kind, 0, false)?)
            }
        })
    }

    /// Reads `bytes` into a tree in the envelope.
    pub fn to_uast(&self, bytes: &[u8]) -> Result<Uast, ObjectError> {
        self.read(bytes).map(Uast::Tree)
    }
}

/// The grammar name of a single-image kind.
fn format_name(kind: FileKind) -> Option<&'static str> {
    match kind {
        FileKind::Elf32 | FileKind::Elf64 => Some("elf"),
        FileKind::Pe32 | FileKind::Pe64 => Some("pe"),
        FileKind::Coff | FileKind::CoffBig => Some("coff"),
        FileKind::MachO32 | FileKind::MachO64 => Some("mach-o"),
        FileKind::Xcoff32 | FileKind::Xcoff64 => Some("xcoff"),
        _ => None,
    }
}

/// A stripped executable or library keeps its imports and exports in the dynamic symbol
/// table alone, so those symbols are read too (`table: dynamic`) where the symbol table
/// does not already name them, and label code all the same.
///
/// A static library: each member, and the image in it when it is an object file.
fn archive_into(builder: &mut TreeBuilder, bytes: &[u8]) -> Result<NodeId, ObjectError> {
    let archive = ArchiveFile::parse(bytes)?;
    let mut members = Vec::new();
    for member in archive.members() {
        let member = member?;
        let (offset, size) = member.file_range();
        let data = member.data(bytes)?;
        let start = data.as_ptr() as usize - bytes.as_ptr() as usize;
        let mut children = Vec::new();
        if let Ok(kind) = FileKind::parse(data)
            && format_name(kind).is_some()
        {
            children.push(image_into(builder, data, kind, start, true)?);
        }
        let name = String::from_utf8_lossy(member.name()).into_owned();
        let attributes = vec![("name".to_string(), AttributeValue::Text(name))];
        let span = Span {
            start: offset,
            end: offset + size,
        };
        members.push(builder.push(ObjectNode::Member.node_type(), span, attributes, &children)?);
    }
    let attributes = vec![(
        "kind".to_string(),
        AttributeValue::Text("static-library".to_string()),
    )];
    let whole = Span {
        start: 0,
        end: bytes.len() as u64,
    };
    Ok(builder.push(ObjectNode::Archive.node_type(), whole, attributes, &members)?)
}

/// A Mach-O universal binary: one member per architecture, each a whole Mach-O image.
fn universal_into<Fat: FatArch>(
    builder: &mut TreeBuilder,
    bytes: &[u8],
    arches: &[Fat],
) -> Result<NodeId, ObjectError> {
    let mut members = Vec::new();
    for arch in arches {
        let (offset, size) = arch.file_range();
        let data = arch.data(bytes)?;
        let kind = FileKind::parse(data)?;
        let image = image_into(builder, data, kind, offset as usize, false)?;
        let span = Span {
            start: offset,
            end: offset + size,
        };
        members.push(builder.push(ObjectNode::Member.node_type(), span, Vec::new(), &[image])?);
    }
    let attributes = vec![(
        "kind".to_string(),
        AttributeValue::Text("universal".to_string()),
    )];
    let whole = Span {
        start: 0,
        end: bytes.len() as u64,
    };
    Ok(builder.push(ObjectNode::Archive.node_type(), whole, attributes, &members)?)
}
