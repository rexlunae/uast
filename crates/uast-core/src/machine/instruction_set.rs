//! The names of instruction sets.

use super::isa_table::ISAS;
use super::{InstructionWidth, IsaKind, IsaRecord, MachineError};
use crate::ByteOrder;
use serde::{Deserialize, Deserializer, Serialize};
use std::{fmt, str::FromStr};

/// An instruction set: the language a processor's machine code is written in.
///
/// The set is closed and registered, so this is a type rather than a string, but it is
/// large (every machine the ELF registry names, plus the GPU and virtual instruction
/// sets that have no ELF code) and grows by data rather than by enum variant, as
/// [`GrammarName`](crate::GrammarName) does. Its properties live in its
/// [`IsaRecord`].
///
/// An instruction set is not a syntax (x86 has AT&T, Intel and NASM spellings) and not
/// a processor (x86-64 is executed by many models with different extensions): those
/// are separate facts and are recorded separately.
///
/// Bi-endian instruction sets (MIPS, PowerPC, Arm) are one instruction set each, not
/// one per byte order: the order a program runs in is a property of the program,
/// stated beside the instruction set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(into = "String")]
pub struct InstructionSet(&'static str);

impl InstructionSet {
    /// Intel x86 (IA-32).
    pub const X86: Self = Self("x86");
    /// AMD64 / Intel 64.
    pub const X86_64: Self = Self("x86-64");
    /// Arm A32.
    pub const ARM: Self = Self("arm");
    /// Arm T32 (Thumb and Thumb-2).
    pub const THUMB: Self = Self("thumb");
    /// Arm A64.
    pub const AARCH64: Self = Self("aarch64");
    /// RISC-V, 32-bit base.
    pub const RISCV32: Self = Self("riscv32");
    /// RISC-V, 64-bit base.
    pub const RISCV64: Self = Self("riscv64");
    /// MIPS, 32-bit.
    pub const MIPS: Self = Self("mips");
    /// MIPS64.
    pub const MIPS64: Self = Self("mips64");
    /// 32-bit PowerPC.
    pub const POWERPC: Self = Self("powerpc");
    /// 64-bit Power ISA.
    pub const POWERPC64: Self = Self("powerpc64");
    /// IBM z/Architecture.
    pub const S390X: Self = Self("s390x");
    /// SPARC V9.
    pub const SPARCV9: Self = Self("sparcv9");
    /// NVIDIA PTX, the virtual instruction set CUDA compiles to.
    pub const PTX: Self = Self("ptx");
    /// NVIDIA SASS, the machine code inside a cubin.
    pub const SASS: Self = Self("sass");
    /// AMD GCN, CDNA and RDNA.
    pub const AMDGCN: Self = Self("amdgcn");
    /// Khronos SPIR-V.
    pub const SPIRV: Self = Self("spirv");
    /// WebAssembly with 32-bit memories.
    pub const WASM32: Self = Self("wasm32");
    /// Intel x86, 16-bit real mode.
    pub const X86_16: Self = Self("x86-16");
    /// Intel MCU (IAMCU).
    pub const IAMCU: Self = Self("iamcu");
    /// SPARC V8.
    pub const SPARC: Self = Self("sparc");
    /// XMOS XCore.
    pub const XCORE: Self = Self("xcore");
    /// Motorola 68000 family.
    pub const M68K: Self = Self("m68k");
    /// Freescale ColdFire.
    pub const COLDFIRE: Self = Self("coldfire");
    /// TI TMS320C6000.
    pub const TMS320C6000: Self = Self("tms320c6000");
    /// Motorola 6809.
    pub const M6809: Self = Self("m6809");
    /// Motorola 68HC05.
    pub const M68HC05: Self = Self("m68hc05");
    /// Motorola 68HC08.
    pub const M68HC08: Self = Self("m68hc08");
    /// Motorola 68HC11.
    pub const M68HC11: Self = Self("m68hc11");
    /// Motorola 68HC12.
    pub const M68HC12: Self = Self("m68hc12");
    /// MOS Technology 6502.
    pub const MOS6502: Self = Self("mos6502");
    /// WDC 65C816.
    pub const WDC65816: Self = Self("wdc65816");
    /// Hitachi / Renesas SuperH.
    pub const SH: Self = Self("sh");
    /// Extended BPF.
    pub const EBPF: Self = Self("ebpf");
    /// Ethereum virtual machine.
    pub const EVM: Self = Self("evm");
    /// Infineon TriCore.
    pub const TRICORE: Self = Self("tricore");
    /// Atmel AVR.
    pub const AVR: Self = Self("avr");
    /// TI MSP430.
    pub const MSP430: Self = Self("msp430");
    /// Sharp SM83 (Game Boy).
    pub const SM83: Self = Self("sm83");
    /// Microchip 8-bit PIC.
    pub const PIC: Self = Self("pic");
    /// Renesas M16C.
    pub const M16C: Self = Self("m16c");
    /// Renesas RX.
    pub const RX: Self = Self("rx");
    /// Qualcomm Hexagon.
    pub const HEXAGON: Self = Self("hexagon");
    /// Intel Itanium (IA-64).
    pub const IA64: Self = Self("ia64");
    /// DEC VAX.
    pub const VAX: Self = Self("vax");
    /// Zilog Z80.
    pub const Z80: Self = Self("z80");
    /// Intel 8051 (MCS-51).
    pub const I8051: Self = Self("8051");
    /// DEC PDP-11.
    pub const PDP11: Self = Self("pdp11");
    /// IBM ESA/390.
    pub const S390: Self = Self("s390");
    /// LoongArch, 32-bit.
    pub const LOONGARCH32: Self = Self("loongarch32");
    /// LoongArch, 64-bit.
    pub const LOONGARCH64: Self = Self("loongarch64");
    /// RISC-V, 128-bit base.
    pub const RISCV128: Self = Self("riscv128");
    /// Tensilica Xtensa.
    pub const XTENSA: Self = Self("xtensa");
    /// Direct3D shader bytecode (DXBC).
    pub const DXBC: Self = Self("dxbc");
    /// AMD R600 (TeraScale).
    pub const R600: Self = Self("r600");

    /// Whether it is an x86 instruction set: 16-, 32- or 64-bit x86, or IAMCU.
    pub fn is_x86(self) -> bool {
        matches!(self, Self::X86 | Self::X86_64 | Self::X86_16 | Self::IAMCU)
    }

    /// Every registered instruction set, in name order.
    pub fn all() -> impl Iterator<Item = Self> {
        ISAS.iter().map(|record| Self(record.name))
    }

    /// The name as written.
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// This instruction set's registry row.
    pub fn record(self) -> &'static IsaRecord {
        // Every value is built from a row of the table, so the lookup cannot miss.
        let index = ISAS
            .binary_search_by(|record| record.name.cmp(self.0))
            .expect("an InstructionSet always names a registered row");
        &ISAS[index]
    }

    /// What executes it.
    pub fn kind(self) -> IsaKind {
        self.record().kind
    }

    /// The width of a general-purpose register, in bits, when the registry records it.
    pub fn word_bits(self) -> Option<u16> {
        self.record().word_bits
    }

    /// The byte orders it runs in, the usual one first.
    pub fn byte_orders(self) -> &'static [ByteOrder] {
        self.record().byte_orders
    }

    /// The usual byte order, when the registry records one.
    pub fn byte_order(self) -> Option<ByteOrder> {
        self.byte_orders().first().copied()
    }

    /// Whether it can run in either byte order.
    pub fn is_bi_endian(self) -> bool {
        self.byte_orders().len() > 1
    }

    /// The byte order a tree must state for code in `order`, or `None` when stating it
    /// would add nothing (spec 0001 §4.4).
    ///
    /// The order changes what the bytes mean only when the instruction set allows more
    /// than one, or when `order` is not the one the registry records: x86 code is always
    /// little-endian, so saying so is noise, while a MIPS or PowerPC program's order is
    /// half of what its bytes are.
    pub fn stated_byte_order(self, order: ByteOrder) -> Option<ByteOrder> {
        match self.byte_orders() {
            [only] if *only == order => None,
            _ => Some(order),
        }
    }

    /// How long one instruction is, when the registry records it.
    pub fn width(self) -> Option<InstructionWidth> {
        self.record().width
    }

    /// The instruction set an ELF header names, given its `e_machine`, whether the file
    /// is ELFCLASS64, and its `e_flags`.
    ///
    /// Where one machine code covers both a 32- and a 64-bit instruction set (RISC-V,
    /// LoongArch, MIPS, s390), the class picks between them. Where it covers only one,
    /// that one is returned whatever the class, because a 32-bit file for a 64-bit
    /// instruction set is an ABI choice (x32), not a different instruction set.
    ///
    /// MIPS is the exception the flags settle: an n32 file is ELFCLASS32 but runs MIPS64
    /// code, and says so with `EF_MIPS_ABI2` or a 64-bit `EF_MIPS_ARCH`, so the class
    /// alone would pick the wrong decoder.
    pub fn of_elf(machine: u16, is_64: bool, flags: u32) -> Option<Self> {
        const EM_MIPS: u16 = 8;
        const EF_MIPS_ABI2: u32 = 0x0000_0020;
        const EF_MIPS_ARCH: u32 = 0xf000_0000;
        // MIPS III, IV, V, 64, 64R2 and 64R6: the architectures with 64-bit registers.
        const MIPS_64_ARCHES: [u32; 6] = [
            0x2000_0000,
            0x3000_0000,
            0x4000_0000,
            0x6000_0000,
            0x8000_0000,
            0xa000_0000,
        ];
        let is_64 = is_64
            || (machine == EM_MIPS
                && (flags & EF_MIPS_ABI2 != 0 || MIPS_64_ARCHES.contains(&(flags & EF_MIPS_ARCH))));

        let mut candidates = ISAS.iter().filter(|record| record.elf.contains(&machine));
        let first = candidates.next()?;
        let Some(second) = candidates.next() else {
            return Some(Self(first.name));
        };
        let bits = if is_64 { 64 } else { 32 };
        [first, second]
            .into_iter()
            .chain(candidates)
            .find(|record| record.word_bits == Some(bits))
            .map(|record| Self(record.name))
    }

    /// The instruction set a PE/COFF header's `Machine` field names.
    pub fn of_pe(machine: u16) -> Option<Self> {
        ISAS.iter()
            .find(|record| record.pe.contains(&machine))
            .map(|record| Self(record.name))
    }

    /// The instruction set a Mach-O header's `cputype` names.
    pub fn of_macho(cputype: u32) -> Option<Self> {
        ISAS.iter()
            .find(|record| record.macho.contains(&cputype))
            .map(|record| Self(record.name))
    }
}

impl FromStr for InstructionSet {
    type Err = MachineError;

    /// Reads a canonical name, or one of a row's aliases (`amd64`, `arm64`), which is
    /// accepted here and never written back.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Ok(index) = ISAS.binary_search_by(|record| record.name.cmp(value)) {
            return Ok(Self(ISAS[index].name));
        }
        ISAS.iter()
            .find(|record| record.aliases.contains(&value))
            .map(|record| Self(record.name))
            .ok_or_else(|| MachineError(format!("{value:?} is not a registered instruction set")))
    }
}

// Written by hand rather than derived: the derive would tie the input's lifetime to the
// `&'static str` inside, and a name read from a file is never `'static`.
impl<'de> Deserialize<'de> for InstructionSet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        name.parse().map_err(serde::de::Error::custom)
    }
}

impl TryFrom<String> for InstructionSet {
    type Error = MachineError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<InstructionSet> for String {
    fn from(value: InstructionSet) -> Self {
        value.0.to_string()
    }
}

impl fmt::Display for InstructionSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::InstructionSet;
    use crate::{ByteOrder, InstructionWidth, IsaKind, machine::isa_table::ISAS};
    use std::collections::HashSet;

    #[test]
    fn the_table_is_sorted_unique_and_well_spelled() {
        for pair in ISAS.windows(2) {
            assert!(
                pair[0].name < pair[1].name,
                "{} before {}",
                pair[0].name,
                pair[1].name
            );
        }
        let mut spellings = HashSet::new();
        for record in ISAS {
            for spelling in std::iter::once(&record.name).chain(record.aliases) {
                assert!(
                    spelling.chars().all(|c| c.is_ascii_lowercase()
                        || c.is_ascii_digit()
                        || matches!(c, '-' | '_')),
                    "{spelling}"
                );
                assert!(spellings.insert(*spelling), "{spelling} names two rows");
            }
            assert!(!record.title.is_empty(), "{} has a title", record.name);
            assert!(record.byte_orders.len() <= 2);
            if let Some(width) = record.width {
                assert!(width.min() >= 1, "{}", record.name);
                assert!(
                    width.max().is_none_or(|max| u32::from(width.min()) <= max),
                    "{}",
                    record.name
                );
                if let crate::InstructionWidth::Variable { min, max, step } = width {
                    assert!(step >= 1 && min % step == 0, "{}", record.name);
                    assert!(
                        max.is_none_or(|max| max % u32::from(step) == 0),
                        "{}",
                        record.name
                    );
                }
            }
        }
    }

    #[test]
    fn every_name_and_alias_parses_and_writes_back_canonically() {
        for isa in InstructionSet::all() {
            assert_eq!(isa.as_str().parse::<InstructionSet>().unwrap(), isa);
            for alias in isa.record().aliases {
                assert_eq!(alias.parse::<InstructionSet>().unwrap(), isa);
            }
            let json = serde_json::to_string(&isa).unwrap();
            assert_eq!(serde_json::from_str::<InstructionSet>(&json).unwrap(), isa);
        }
        assert_eq!(
            "amd64".parse::<InstructionSet>().unwrap().to_string(),
            "x86-64"
        );
        assert!("x86_65".parse::<InstructionSet>().is_err());
        assert!(serde_json::from_str::<InstructionSet>("\"pentium-pro\"").is_err());
    }

    #[test]
    fn the_constants_name_registered_rows() {
        for isa in [
            InstructionSet::X86,
            InstructionSet::X86_64,
            InstructionSet::ARM,
            InstructionSet::THUMB,
            InstructionSet::AARCH64,
            InstructionSet::RISCV32,
            InstructionSet::RISCV64,
            InstructionSet::MIPS,
            InstructionSet::MIPS64,
            InstructionSet::POWERPC,
            InstructionSet::POWERPC64,
            InstructionSet::S390X,
            InstructionSet::SPARCV9,
            InstructionSet::PTX,
            InstructionSet::SASS,
            InstructionSet::AMDGCN,
            InstructionSet::SPIRV,
            InstructionSet::WASM32,
            InstructionSet::X86_16,
            InstructionSet::IAMCU,
            InstructionSet::SPARC,
            InstructionSet::XCORE,
            InstructionSet::M68K,
            InstructionSet::COLDFIRE,
            InstructionSet::TMS320C6000,
            InstructionSet::M6809,
            InstructionSet::M68HC05,
            InstructionSet::M68HC08,
            InstructionSet::M68HC11,
            InstructionSet::M68HC12,
            InstructionSet::MOS6502,
            InstructionSet::WDC65816,
            InstructionSet::SH,
            InstructionSet::EBPF,
            InstructionSet::EVM,
            InstructionSet::TRICORE,
            InstructionSet::AVR,
            InstructionSet::MSP430,
            InstructionSet::SM83,
            InstructionSet::PIC,
            InstructionSet::M16C,
            InstructionSet::RX,
            InstructionSet::HEXAGON,
            InstructionSet::IA64,
            InstructionSet::VAX,
            InstructionSet::Z80,
            InstructionSet::I8051,
            InstructionSet::PDP11,
            InstructionSet::S390,
            InstructionSet::LOONGARCH32,
            InstructionSet::LOONGARCH64,
            InstructionSet::RISCV128,
            InstructionSet::XTENSA,
            InstructionSet::DXBC,
            InstructionSet::R600,
        ] {
            assert_eq!(isa.as_str().parse::<InstructionSet>().unwrap(), isa);
        }
    }

    #[test]
    fn a_shared_elf_code_is_told_apart_by_word_size() {
        for record in ISAS {
            for &code in record.elf {
                let sharing: Vec<_> = ISAS
                    .iter()
                    .filter(|other| other.elf.contains(&code))
                    .collect();
                if sharing.len() > 1 {
                    let widths: HashSet<_> = sharing.iter().map(|other| other.word_bits).collect();
                    assert_eq!(
                        widths.len(),
                        sharing.len(),
                        "ELF machine {code} is ambiguous"
                    );
                    assert!(widths.iter().all(Option::is_some), "ELF machine {code}");
                }
            }
        }
    }

    #[test]
    fn pe_and_macho_codes_name_one_row_each() {
        let mut pe = HashSet::new();
        let mut macho = HashSet::new();
        for record in ISAS {
            for code in record.pe {
                assert!(pe.insert(code), "PE machine {code:#x} names two rows");
            }
            for code in record.macho {
                assert!(
                    macho.insert(code),
                    "Mach-O cputype {code:#x} names two rows"
                );
            }
        }
    }

    #[test]
    fn headers_resolve_to_the_instruction_sets_they_name() {
        // ELF: x86-64 is 62, AArch64 183, RISC-V 243 for both widths, CUDA 190, AMDGPU 224.
        assert_eq!(
            InstructionSet::of_elf(62, true, 0),
            Some(InstructionSet::X86_64)
        );
        assert_eq!(
            InstructionSet::of_elf(62, false, 0),
            Some(InstructionSet::X86_64),
            "x32 is an ABI of x86-64, not another instruction set"
        );
        assert_eq!(
            InstructionSet::of_elf(183, true, 0),
            Some(InstructionSet::AARCH64)
        );
        assert_eq!(
            InstructionSet::of_elf(243, false, 0),
            Some(InstructionSet::RISCV32)
        );
        assert_eq!(
            InstructionSet::of_elf(243, true, 0),
            Some(InstructionSet::RISCV64)
        );
        assert_eq!(
            InstructionSet::of_elf(8, true, 0),
            Some(InstructionSet::MIPS64)
        );
        assert_eq!(
            InstructionSet::of_elf(8, false, 0),
            Some(InstructionSet::MIPS)
        );
        // n32: ELFCLASS32 with EF_MIPS_ABI2, and o32 built for MIPS64 (EF_MIPS_ARCH_64).
        assert_eq!(
            InstructionSet::of_elf(8, false, 0x20),
            Some(InstructionSet::MIPS64)
        );
        assert_eq!(
            InstructionSet::of_elf(8, false, 0x6000_0000),
            Some(InstructionSet::MIPS64)
        );
        // MIPS32R2 (EF_MIPS_ARCH_32R2) stays 32-bit.
        assert_eq!(
            InstructionSet::of_elf(8, false, 0x7000_0000),
            Some(InstructionSet::MIPS)
        );
        assert_eq!(
            InstructionSet::of_elf(22, true, 0),
            Some(InstructionSet::S390X)
        );
        assert_eq!(
            InstructionSet::of_elf(190, true, 0),
            Some(InstructionSet::SASS)
        );
        assert_eq!(
            InstructionSet::of_elf(224, true, 0),
            Some(InstructionSet::AMDGCN)
        );
        assert_eq!(
            InstructionSet::of_elf(0x9026, true, 0).unwrap().as_str(),
            "alpha"
        );
        assert_eq!(InstructionSet::of_elf(0, true, 0), None);
        // PE/COFF: AMD64, ARM64, ARM64EC (which runs AArch64 code), Thumb-2.
        assert_eq!(InstructionSet::of_pe(0x8664), Some(InstructionSet::X86_64));
        assert_eq!(InstructionSet::of_pe(0xaa64), Some(InstructionSet::AARCH64));
        assert_eq!(InstructionSet::of_pe(0xa641), Some(InstructionSet::AARCH64));
        assert_eq!(InstructionSet::of_pe(0x01c4), Some(InstructionSet::THUMB));
        assert_eq!(InstructionSet::of_pe(0x5064), Some(InstructionSet::RISCV64));
        // Mach-O: CPU_TYPE_X86_64 and CPU_TYPE_ARM64 carry the 64-bit ABI flag.
        assert_eq!(
            InstructionSet::of_macho(0x0100_0007),
            Some(InstructionSet::X86_64)
        );
        assert_eq!(
            InstructionSet::of_macho(0x0100_000c),
            Some(InstructionSet::AARCH64)
        );
        assert_eq!(InstructionSet::of_macho(18), Some(InstructionSet::POWERPC));
    }

    #[test]
    fn properties_are_what_the_architectures_define() {
        let x86_64 = InstructionSet::X86_64;
        assert_eq!(x86_64.kind(), IsaKind::Cpu);
        assert_eq!(x86_64.word_bits(), Some(64));
        assert_eq!(x86_64.byte_order(), Some(ByteOrder::Little));
        assert_eq!(
            x86_64.width(),
            Some(InstructionWidth::Variable {
                min: 1,
                max: Some(15),
                step: 1
            })
        );
        assert!(!x86_64.is_bi_endian());

        assert_eq!(
            InstructionSet::AARCH64.width(),
            Some(InstructionWidth::Fixed(4))
        );
        assert!(InstructionSet::MIPS.is_bi_endian());
        assert_eq!(InstructionSet::MIPS.byte_order(), Some(ByteOrder::Big));
        assert_eq!(InstructionSet::S390X.byte_orders(), &[ByteOrder::Big]);
        assert_eq!(InstructionSet::SASS.kind(), IsaKind::Gpu);
        assert_eq!(InstructionSet::AMDGCN.kind(), IsaKind::Gpu);
        assert_eq!(InstructionSet::PTX.kind(), IsaKind::Virtual);
        assert_eq!(InstructionSet::SPIRV.kind(), IsaKind::Virtual);
        assert_eq!(
            "hexagon".parse::<InstructionSet>().unwrap().kind(),
            IsaKind::Dsp
        );
    }

    #[test]
    fn an_order_is_stated_only_where_it_changes_meaning() {
        assert_eq!(
            InstructionSet::X86_64.stated_byte_order(ByteOrder::Little),
            None
        );
        assert_eq!(
            InstructionSet::X86_64.stated_byte_order(ByteOrder::Big),
            Some(ByteOrder::Big),
            "an order the registry does not expect is stated"
        );
        for order in [ByteOrder::Little, ByteOrder::Big] {
            assert_eq!(InstructionSet::MIPS.stated_byte_order(order), Some(order));
            assert_eq!(
                InstructionSet::POWERPC64.stated_byte_order(order),
                Some(order)
            );
        }
        // An instruction set with no recorded order cannot have a default to omit.
        let ptx = InstructionSet::PTX;
        assert!(ptx.byte_orders().is_empty());
        assert_eq!(
            ptx.stated_byte_order(ByteOrder::Little),
            Some(ByteOrder::Little)
        );
    }

    #[test]
    fn every_elf_machine_is_named() {
        // The registry is seeded from the full ELF machine table, so the common machines
        // and the obscure ones alike resolve.
        for code in [
            2u16, 3, 4, 8, 20, 21, 22, 40, 42, 43, 50, 62, 83, 94, 105, 164, 183, 190, 220, 224,
            243, 247, 258,
        ] {
            assert!(
                InstructionSet::of_elf(code, true, 0).is_some(),
                "ELF machine {code}"
            );
        }
        assert!(ISAS.len() > 200, "{}", ISAS.len());
    }
}
