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
    step: u8,
}

impl CapstoneTarget {
    /// The setup for `isa` in byte order `order`, or `None` when Capstone does not
    /// decode `isa`, or not in that order.
    pub fn of(isa: InstructionSet, order: ByteOrder) -> Option<Self> {
        let (arch, mode, extra, step): (Arch, Mode, &[ExtraMode], u8) = match isa.as_str() {
            "x86-16" => (Arch::X86, Mode::Mode16, &[], 1),
            "x86" | "iamcu" => (Arch::X86, Mode::Mode32, &[], 1),
            "x86-64" => (Arch::X86, Mode::Mode64, &[], 1),
            "arm" => (Arch::ARM, Mode::Arm, &[ExtraMode::V8], 4),
            "thumb" => (Arch::ARM, Mode::Thumb, &[ExtraMode::V8], 2),
            "aarch64" => (Arch::ARM64, Mode::Arm, &[], 4),
            "mips" => (Arch::MIPS, Mode::Mips32, &[], 4),
            "mips64" => (Arch::MIPS, Mode::Mips64, &[], 4),
            "powerpc" => (Arch::PPC, Mode::Mode32, &[], 4),
            "powerpc64" => (Arch::PPC, Mode::Mode64, &[], 4),
            "sparc" => (Arch::SPARC, Mode::Default, &[], 4),
            "sparcv9" => (Arch::SPARC, Mode::V9, &[], 4),
            "s390x" => (Arch::SYSZ, Mode::Default, &[], 2),
            "xcore" => (Arch::XCORE, Mode::Default, &[], 2),
            "m68k" => (Arch::M68K, Mode::M68k040, &[], 2),
            "tms320c6000" => (Arch::TMS320C64X, Mode::Default, &[], 4),
            "m6809" => (Arch::M680X, Mode::M680x6809, &[], 1),
            "m68hc05" => (Arch::M680X, Mode::M680x6805, &[], 1),
            "m68hc08" => (Arch::M680X, Mode::M680x6808, &[], 1),
            "m68hc11" => (Arch::M680X, Mode::M680x6811, &[], 1),
            "m68hc12" => (Arch::M680X, Mode::M680xCpu12, &[], 1),
            "mos6502" => (Arch::MOS65XX, Mode::Mos65xx6502, &[], 1),
            "wdc65816" => (Arch::MOS65XX, Mode::Mos65xx65816LongMx, &[], 1),
            "sh" => (Arch::SH, Mode::Sh4a, &[], 2),
            "riscv32" => (Arch::RISCV, Mode::RiscV32, &[ExtraMode::RiscVC], 2),
            "riscv64" => (Arch::RISCV, Mode::RiscV64, &[ExtraMode::RiscVC], 2),
            "ebpf" => (Arch::BPF, Mode::Ebpf, &[], 8),
            "evm" => (Arch::EVM, Mode::Default, &[], 1),
            "tricore" => (Arch::TRICORE, Mode::TriCore162, &[], 2),
            _ => return None,
        };
        // The 65C816's accumulator and index widths are processor state (the M and X
        // flags), which a byte stream does not carry, and Capstone will not decode the
        // 8-bit reset state, so the native 16-bit state compiled code runs in is assumed.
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
            step,
        })
    }

    /// The syntax Capstone prints for this target.
    pub fn syntax(&self) -> AssemblySyntax {
        self.syntax
    }

    /// The alignment, in bytes, at which an instruction may start in the mode Capstone
    /// decodes: where the read resumes after bytes that will not decode. It is the
    /// decoder's, not the instruction set's, because a mode may leave out the short
    /// encodings an instruction set has (microMIPS is not decoded as MIPS).
    pub fn step(&self) -> usize {
        usize::from(self.step)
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
