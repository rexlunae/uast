use super::{InstructionWidth, IsaKind};
use crate::ByteOrder;

/// One row of the instruction-set registry: what an instruction set is called, what
/// executes it, and the codes the executable formats name it by.
///
/// Rows are compile-time data, so a property this registry does not know is `None` or
/// empty rather than guessed: the ELF table names about two hundred machines, and for
/// many of them only the name is on record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IsaRecord {
    /// The canonical name: lower case, `-` between words (`x86-64`, `aarch64`, `sass`).
    pub name: &'static str,
    /// What the vendor or the ELF registry calls it.
    pub title: &'static str,
    /// Other spellings accepted at a boundary (`amd64`, `arm64`), never written back.
    pub aliases: &'static [&'static str],
    /// What executes it.
    pub kind: IsaKind,
    /// The width of a general-purpose register, in bits, when there is one.
    pub word_bits: Option<u16>,
    /// The byte orders it runs in, the usual one first. Two entries mean bi-endian;
    /// none means the registry does not record it.
    pub byte_orders: &'static [ByteOrder],
    /// How long one instruction is.
    pub width: Option<InstructionWidth>,
    /// The ELF `e_machine` values that name it.
    pub elf: &'static [u16],
    /// The PE/COFF `Machine` values that name it.
    pub pe: &'static [u16],
    /// The Mach-O `cputype` values that name it, with the 64-bit ABI flag included.
    pub macho: &'static [u32],
}

impl IsaRecord {
    /// A row with only a name, a title and a kind; the rest is filled in by the
    /// builder methods, so the table reads as one line per fact.
    pub(crate) const fn new(name: &'static str, title: &'static str, kind: IsaKind) -> Self {
        Self {
            name,
            title,
            aliases: &[],
            kind,
            word_bits: None,
            byte_orders: &[],
            width: None,
            elf: &[],
            pe: &[],
            macho: &[],
        }
    }

    pub(crate) const fn aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }

    pub(crate) const fn bits(mut self, bits: u16) -> Self {
        self.word_bits = Some(bits);
        self
    }

    pub(crate) const fn orders(mut self, orders: &'static [ByteOrder]) -> Self {
        self.byte_orders = orders;
        self
    }

    pub(crate) const fn fixed(mut self, bytes: u8) -> Self {
        self.width = Some(InstructionWidth::Fixed(bytes));
        self
    }

    /// Lengths from `min` to `max` bytes in whole bytes.
    pub(crate) const fn variable(self, min: u8, max: u8) -> Self {
        self.stepped(min, max as u32, 1)
    }

    /// Lengths from `min` to `max` bytes, in units of `step` bytes.
    pub(crate) const fn stepped(mut self, min: u8, max: u32, step: u8) -> Self {
        self.width = Some(InstructionWidth::Variable {
            min,
            max: Some(max),
            step,
        });
        self
    }

    /// Lengths of at least `min` bytes in units of `step`, with no upper bound.
    pub(crate) const fn unbounded(mut self, min: u8, step: u8) -> Self {
        self.width = Some(InstructionWidth::Variable {
            min,
            max: None,
            step,
        });
        self
    }

    /// Bundles of `bytes` bytes holding `slots` instructions.
    pub(crate) const fn bundle(mut self, bytes: u8, slots: u8) -> Self {
        self.width = Some(InstructionWidth::Bundle { bytes, slots });
        self
    }

    pub(crate) const fn elf(mut self, codes: &'static [u16]) -> Self {
        self.elf = codes;
        self
    }

    pub(crate) const fn pe(mut self, codes: &'static [u16]) -> Self {
        self.pe = codes;
        self
    }

    pub(crate) const fn macho(mut self, codes: &'static [u32]) -> Self {
        self.macho = codes;
        self
    }
}
