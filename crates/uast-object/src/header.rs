//! What an object file's header says about the code it holds, read from the raw
//! header so that the registry's own tables (`InstructionSet::of_elf` and its
//! siblings) decide the instruction set.

use object::FileKind;
use uast_core::{AttributeValue, ByteOrder, InstructionSet};
use uast_machine::{AmdgpuReader, SassReader};

use crate::amdgpu;

/// The facts a header states: the format's name, the processor, the byte order and
/// the word size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Header {
    /// The format, as a grammar name (`elf`, `pe`, `coff`, `mach-o`, `xcoff`).
    pub(crate) language: &'static str,
    /// The instruction set, when the registry knows the header's machine number.
    pub(crate) isa: Option<InstructionSet>,
    /// The byte order of the header, and of the code unless an instruction set says
    /// otherwise.
    pub(crate) order: ByteOrder,
    /// 32 or 64.
    pub(crate) bits: u8,
    /// The machine number the header gives (`e_machine`, a PE machine, a Mach-O CPU
    /// type), which names the processor even where the registry does not.
    pub(crate) machine: u32,
    /// Processor-specific flags (`e_flags`, a Mach-O CPU subtype), where the format
    /// has them.
    pub(crate) flags: Option<u32>,
    /// Where the header ends in the file: the ELF header, the DOS header and stub
    /// through the COFF header, or the fixed Mach-O header.
    pub(crate) end: u64,
    /// The reader for a cubin's SASS, which knows the GPU generation its `e_flags`
    /// name.
    pub(crate) sass: Option<SassReader>,
    /// The reader for an AMDGPU code object's machine code, which knows the
    /// generation of the processor its flags name.
    pub(crate) amdgpu: Option<AmdgpuReader>,
}

impl Header {
    /// The header of `bytes`, a file of kind `kind`, or `None` for a kind that is not
    /// one image.
    pub(crate) fn of(bytes: &[u8], kind: FileKind) -> Option<Self> {
        match kind {
            FileKind::Elf32 | FileKind::Elf64 => {
                let is_64 = kind == FileKind::Elf64;
                let order = match bytes.get(5)? {
                    2 => ByteOrder::Big,
                    _ => ByteOrder::Little,
                };
                let machine = order.read_u16(bytes.get(18..20)?)?;
                let flags_at = if is_64 { 48 } else { 36 };
                let flags = order.read_u32(bytes.get(flags_at..flags_at + 4)?)?;
                let size_at = flags_at + 4;
                let size = order.read_u16(bytes.get(size_at..size_at + 2)?)?;
                // EM_CUDA; the ABI version, in `e_ident`, says where the flags keep
                // the generation.
                let sass = (machine == 190)
                    .then(|| SassReader::of_cubin(flags, *bytes.get(8)?))
                    .flatten();
                // EM_AMDGPU, whose flags, OS ABI and ABI version name the processor.
                let amdgpu = (machine == 224)
                    .then(|| amdgpu_reader(flags, *bytes.get(7)?, *bytes.get(8)?))
                    .flatten();
                Some(Self {
                    language: "elf",
                    isa: InstructionSet::of_elf(machine, is_64, flags),
                    order,
                    bits: if is_64 { 64 } else { 32 },
                    machine: machine.into(),
                    flags: Some(flags),
                    end: size.into(),
                    sass,
                    amdgpu,
                })
            }
            FileKind::Pe32 | FileKind::Pe64 => {
                let pe = ByteOrder::Little.read_u32(bytes.get(0x3C..0x40)?)? as usize;
                let machine = ByteOrder::Little.read_u16(bytes.get(pe + 4..pe + 6)?)?;
                Some(Self {
                    language: "pe",
                    isa: InstructionSet::of_pe(machine),
                    order: ByteOrder::Little,
                    bits: if kind == FileKind::Pe64 { 64 } else { 32 },
                    machine: machine.into(),
                    flags: None,
                    // The signature `PE\0\0` and the 20-byte COFF header.
                    end: (pe + 24) as u64,
                    sass: None,
                    amdgpu: None,
                })
            }
            FileKind::Coff | FileKind::CoffBig => {
                // A big-object COFF file opens with a 0, 0xFFFF signature and keeps its
                // machine at byte 6; a plain one opens with the machine.
                let at = if kind == FileKind::CoffBig { 6 } else { 0 };
                let machine = ByteOrder::Little.read_u16(bytes.get(at..at + 2)?)?;
                let isa = InstructionSet::of_pe(machine);
                Some(Self {
                    language: "coff",
                    isa,
                    order: ByteOrder::Little,
                    bits: isa
                        .and_then(InstructionSet::word_bits)
                        .map_or(32, |bits| u8::try_from(bits).unwrap_or(64)),
                    machine: machine.into(),
                    flags: None,
                    end: if kind == FileKind::CoffBig { 56 } else { 20 },
                    sass: None,
                    amdgpu: None,
                })
            }
            FileKind::MachO32 | FileKind::MachO64 => {
                // The magic is written in the file's own byte order.
                let order = match bytes.get(..4)? {
                    [0xFE, 0xED, 0xFA, _] => ByteOrder::Big,
                    _ => ByteOrder::Little,
                };
                let cputype = order.read_u32(bytes.get(4..8)?)?;
                let subtype = order.read_u32(bytes.get(8..12)?)?;
                let is_64 = kind == FileKind::MachO64;
                Some(Self {
                    language: "mach-o",
                    isa: InstructionSet::of_macho(cputype),
                    order,
                    bits: if is_64 { 64 } else { 32 },
                    machine: cputype,
                    flags: Some(subtype),
                    end: if is_64 { 32 } else { 28 },
                    sass: None,
                    amdgpu: None,
                })
            }
            FileKind::Xcoff32 | FileKind::Xcoff64 => {
                let is_64 = kind == FileKind::Xcoff64;
                Some(Self {
                    language: "xcoff",
                    isa: Some(if is_64 {
                        InstructionSet::POWERPC64
                    } else {
                        InstructionSet::POWERPC
                    }),
                    order: ByteOrder::Big,
                    bits: if is_64 { 64 } else { 32 },
                    machine: ByteOrder::Big.read_u16(bytes.get(..2)?)?.into(),
                    flags: None,
                    end: if is_64 { 24 } else { 20 },
                    sass: None,
                    amdgpu: None,
                })
            }
            _ => None,
        }
    }
}

/// The reader for the code of the AMDGPU processor the header names, if the tables
/// read its generation.
fn amdgpu_reader(flags: u32, os_abi: u8, abi_version: u8) -> Option<AmdgpuReader> {
    amdgpu::attributes(flags, os_abi, abi_version)
        .into_iter()
        .find_map(|(key, value)| match value {
            AttributeValue::Text(processor) if key == "processor" => {
                AmdgpuReader::of_processor(&processor)
            }
            _ => None,
        })
}
