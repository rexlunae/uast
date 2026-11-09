use capstone::{Arch, Capstone, Endian, ExtraMode, Mode};
use uast_core::{AssemblySyntax, ByteOrder, InstructionSet};

/// How Capstone is set up to decode one instruction set: its architecture, mode, extra
/// modes and byte order, and the syntax it prints, so the printed text can be read back
/// by the assembly reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapstoneTarget {
    arch: Arch,
    mode: Mode,
    extra: Vec<ExtraMode>,
    endian: Option<Endian>,
    syntax: AssemblySyntax,
}

impl CapstoneTarget {
    /// The setup for `isa` in byte order `order`, or `None` when Capstone does not
    /// decode `isa`, or not in that order.
    pub fn of(isa: InstructionSet, order: ByteOrder) -> Option<Self> {
        let (arch, mode, extra): (Arch, Mode, &[ExtraMode]) = match isa.as_str() {
            "x86-16" => (Arch::X86, Mode::Mode16, &[]),
            "x86" | "iamcu" => (Arch::X86, Mode::Mode32, &[]),
            "x86-64" => (Arch::X86, Mode::Mode64, &[]),
            "arm" => (Arch::ARM, Mode::Arm, &[ExtraMode::V8]),
            "thumb" => (Arch::ARM, Mode::Thumb, &[ExtraMode::V8]),
            "aarch64" => (Arch::ARM64, Mode::Arm, &[]),
            "mips" => (Arch::MIPS, Mode::Mips32, &[]),
            "mips64" => (Arch::MIPS, Mode::Mips64, &[]),
            "powerpc" => (Arch::PPC, Mode::Mode32, &[]),
            "powerpc64" => (Arch::PPC, Mode::Mode64, &[]),
            "sparc" => (Arch::SPARC, Mode::Default, &[]),
            "sparcv9" => (Arch::SPARC, Mode::V9, &[]),
            "s390x" => (Arch::SYSZ, Mode::Default, &[]),
            "xcore" => (Arch::XCORE, Mode::Default, &[]),
            "m68k" => (Arch::M68K, Mode::M68k040, &[]),
            "tms320c6000" => (Arch::TMS320C64X, Mode::Default, &[]),
            "m6809" => (Arch::M680X, Mode::M680x6809, &[]),
            "m68hc05" => (Arch::M680X, Mode::M680x6805, &[]),
            "m68hc08" => (Arch::M680X, Mode::M680x6808, &[]),
            "m68hc11" => (Arch::M680X, Mode::M680x6811, &[]),
            "m68hc12" => (Arch::M680X, Mode::M680xCpu12, &[]),
            "mos6502" => (Arch::MOS65XX, Mode::Mos65xx6502, &[]),
            "wdc65816" => (Arch::MOS65XX, Mode::Mos65xx65816, &[]),
            "sh" => (Arch::SH, Mode::Sh4a, &[]),
            "riscv32" => (Arch::RISCV, Mode::RiscV32, &[ExtraMode::RiscVC]),
            "riscv64" => (Arch::RISCV, Mode::RiscV64, &[ExtraMode::RiscVC]),
            "ebpf" => (Arch::BPF, Mode::Ebpf, &[]),
            "evm" => (Arch::EVM, Mode::Default, &[]),
            "tricore" => (Arch::TRICORE, Mode::TriCore162, &[]),
            _ => return None,
        };
        // An order the instruction set does not run in is not decoded, rather than
        // decoded as nonsense.
        let orders = isa.byte_orders();
        if !orders.is_empty() && !orders.contains(&order) {
            return None;
        }
        let endian = isa.is_bi_endian().then_some(match order {
            ByteOrder::Little => Endian::Little,
            ByteOrder::Big => Endian::Big,
        });
        let syntax = if arch == Arch::X86 {
            AssemblySyntax::Intel
        } else {
            AssemblySyntax::Gnu
        };
        Some(Self {
            arch,
            mode,
            extra: extra.to_vec(),
            endian,
            syntax,
        })
    }

    /// The syntax Capstone prints for this target.
    pub fn syntax(&self) -> AssemblySyntax {
        self.syntax
    }

    /// A Capstone handle for this target.
    pub fn build(&self) -> Result<Capstone, capstone::Error> {
        Capstone::new_raw(
            self.arch,
            self.mode,
            self.extra.iter().copied(),
            self.endian,
        )
    }
}
