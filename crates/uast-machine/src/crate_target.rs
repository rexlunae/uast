use std::cell::RefCell;
use uast_core::{AssemblySyntax, AttributeValue, InstructionSet};

use crate::{DecodedSlot, vax_text, z80_window::Z80Window};

/// An instruction set Capstone does not decode, read through a decoder crate instead
/// (plan step M5).
///
/// Each decoder reads one instruction from the bytes before it and prints it, and the
/// assembly reader then reads the text, as it reads Capstone's. The decoders are the
/// yaxpeax project's `yaxpeax-avr`, `-msp430`, `-sm83` (the Game Boy's CPU), `-pic18`,
/// `-m16c`, `-rx`, `-hexagon` and `-ia64`; `vax-disassembler`; `ez80`'s Z80
/// disassembler; and `i8051`'s decoder. Where a crate prints a notation GNU `as` does
/// not read, the text is put in GNU's: VAX operands are printed afresh, Z80 numbers
/// lose their `$`, and branch targets become the addresses they reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrateTarget {
    /// Atmel and Microchip AVR.
    Avr,
    /// Texas Instruments MSP430.
    Msp430,
    /// Sharp SM83, the Game Boy's CPU.
    Sm83,
    /// Microchip PIC18, the 8-bit PIC family ELF's `EM_PIC` is used for.
    Pic18,
    /// Renesas M16C.
    M16c,
    /// Renesas RX.
    Rx,
    /// Qualcomm Hexagon, read a packet at a time.
    Hexagon,
    /// Intel Itanium, read a sixteen-byte bundle of up to three instructions at a time.
    Ia64,
    /// DEC VAX.
    Vax,
    /// Zilog Z80.
    Z80,
    /// Intel 8051 (MCS-51).
    I8051,
}

thread_local! {
    /// The `ez80` disassembler, which is a whole CPU and is costly to build.
    static Z80_CPU: RefCell<ez80::Cpu> = RefCell::new(ez80::Cpu::new_z80());
}

/// Decodes one instruction of `$arch` from `$bytes` with the traits of `$traits`
/// (yaxpeax-arch 0.2 or 0.3): its length in bytes and its text.
macro_rules! decode_with {
    ($arch:ty, $traits:ident, $bytes:expr) => {{
        use $traits::{AddressBase, AddressDiff, Arch, Decoder, LengthedInstruction, U8Reader};
        let bytes: &[u8] = $bytes;
        let mut reader = U8Reader::new(bytes);
        let instruction = <$arch as Arch>::Decoder::default()
            .decode(&mut reader)
            .ok()?;
        let length = AddressDiff::to_const(&instruction.len()).to_linear();
        (length > 0 && length <= bytes.len()).then(|| (length, instruction.to_string()))
    }};
}

impl CrateTarget {
    /// The decoder for `isa`, if a yaxpeax crate reads it.
    pub fn of(isa: InstructionSet) -> Option<Self> {
        Some(match isa {
            InstructionSet::AVR => Self::Avr,
            InstructionSet::MSP430 => Self::Msp430,
            InstructionSet::SM83 => Self::Sm83,
            InstructionSet::PIC => Self::Pic18,
            InstructionSet::M16C => Self::M16c,
            InstructionSet::RX => Self::Rx,
            InstructionSet::HEXAGON => Self::Hexagon,
            InstructionSet::IA64 => Self::Ia64,
            InstructionSet::VAX => Self::Vax,
            InstructionSet::Z80 => Self::Z80,
            InstructionSet::I8051 => Self::I8051,
            _ => return None,
        })
    }

    /// The syntax the decoder prints, which the assembly reader reads.
    pub const fn syntax(self) -> AssemblySyntax {
        AssemblySyntax::Gnu
    }

    /// The instructions `bytes` open with, decoded at `address`: their length in bytes
    /// and each instruction, or `None` when they do not decode. Every decoder but
    /// IA-64's finds one instruction.
    pub fn decode(self, bytes: &[u8], address: u64) -> Option<(usize, Vec<DecodedSlot>)> {
        let single = |(length, text): (usize, String)| (length, vec![DecodedSlot::text(text)]);
        match self {
            Self::Ia64 => ia64(bytes, address),
            Self::Vax => vax(bytes, address).map(single),
            Self::Z80 => z80(bytes, address).map(single),
            Self::I8051 => i8051(bytes, address).map(single),
            _ => self.yaxpeax(bytes).map(single),
        }
    }

    /// One instruction of a yaxpeax decoder for a set other than IA-64.
    fn yaxpeax(self, bytes: &[u8]) -> Option<(usize, String)> {
        match self {
            Self::Avr => decode_with!(yaxpeax_avr::AVR, yaxpeax_arch_02, bytes),
            Self::Msp430 => decode_with!(yaxpeax_msp430::MSP430, yaxpeax_arch, bytes),
            Self::Sm83 => decode_with!(yaxpeax_sm83::SM83, yaxpeax_arch_02, bytes),
            Self::Pic18 => decode_with!(yaxpeax_pic18::PIC18, yaxpeax_arch_02, bytes),
            Self::M16c => decode_with!(yaxpeax_m16c::M16C, yaxpeax_arch_02, bytes),
            Self::Rx => decode_with!(yaxpeax_rx::RX, yaxpeax_arch_02, bytes),
            Self::Hexagon => decode_with!(yaxpeax_hexagon::Hexagon, yaxpeax_arch, bytes),
            Self::Ia64 | Self::Vax | Self::Z80 | Self::I8051 => None,
        }
    }

    /// How many bytes to pass over when `bytes` do not decode, to where an
    /// instruction may start: the smallest instruction, or for Hexagon the rest of
    /// the packet, whose last word says so in its parse bits (bits 14 and 15, `11`
    /// or a duplex's `00`), and for IA-64 the rest of the bundle.
    pub fn skip(self, bytes: &[u8]) -> usize {
        let step = match self {
            Self::Sm83 | Self::M16c | Self::Rx | Self::Vax | Self::Z80 | Self::I8051 => 1,
            Self::Ia64 => 16,
            Self::Avr | Self::Msp430 | Self::Pic18 => 2,
            Self::Hexagon => {
                let words = bytes.as_chunks::<4>().0;
                let end = words
                    .iter()
                    .position(|word| matches!((u32::from_le_bytes(*word) >> 14) & 0b11, 0 | 3));
                return end.map_or(bytes.len(), |index| (index + 1) * 4);
            }
        };
        step.min(bytes.len()).max(1)
    }
}

/// An IA-64 bundle: each instruction in it, with its `slot`, the execution `unit` its
/// template gives it (`M`, `I`, `F`, `B`, or `L` and `X` for a long immediate's two
/// slots) and whether a `stop` follows it.
///
/// Instructions are fetched little-endian whatever order the program's data is in.
/// The decoder writes a qualifying predicate with two digits (`(p07)`) and a branch
/// target relative to the bundle (`$+0x30`); GNU writes `(p7)` and the address.
fn ia64(bytes: &[u8], address: u64) -> Option<(usize, Vec<DecodedSlot>)> {
    use yaxpeax_arch::{Arch, Decoder, U8Reader};
    let mut reader = U8Reader::new(bytes);
    let bundle = <yaxpeax_ia64::IA64 as Arch>::Decoder::default()
        .decode(&mut reader)
        .ok()?;
    let instructions = bundle.instructions();
    if instructions.is_empty() || bytes.len() < 16 {
        return None;
    }
    // `[MIB] a; b;; c;;`: the template, then each instruction, a stop written as `;;`.
    let printed = bundle.to_string();
    let units = printed.get(1..4)?.to_string();
    let mut rest = printed.get(6..)?;
    let mut slots = Vec::with_capacity(instructions.len());
    for (index, instruction) in instructions.iter().enumerate() {
        let text = instruction.to_string();
        rest = rest.strip_prefix(text.as_str())?;
        let stop = rest.starts_with(";;");
        rest = rest.trim_start_matches(';').trim_start();
        // An `MLX` bundle's long immediate fills slots 1 and 2 and is one instruction,
        // the second, whose unit is `L`.
        let unit = units.get(index..index + 1)?;
        let mut attributes = vec![
            ("slot".to_string(), AttributeValue::Integer(index as i64)),
            ("unit".to_string(), AttributeValue::Text(unit.to_string())),
        ];
        if stop {
            attributes.push(("stop".to_string(), AttributeValue::Flag(true)));
        }
        slots.push(DecodedSlot {
            text: ia64_gnu(&text, address),
            attributes,
        });
    }
    Some((16, slots))
}

/// An IA-64 instruction's text with GNU's spellings: `(p7)` for `(p07)`, and the
/// address a `$+0x30` or `$-0x30` target reaches from the bundle at `address`.
fn ia64_gnu(text: &str, address: u64) -> String {
    let mut text = text.to_string();
    if let Some(rest) = text.strip_prefix("(p")
        && let Some((number, after)) = rest.split_once(')')
        && let Ok(number) = number.parse::<u8>()
    {
        text = format!("(p{number}){after}");
    }
    for (mark, negative) in [("$+0x", false), ("$-0x", true)] {
        if let Some(at) = text.find(mark) {
            let digits = &text[at + mark.len()..];
            let end = digits
                .find(|c: char| !c.is_ascii_hexdigit())
                .unwrap_or(digits.len());
            if let Ok(offset) = u64::from_str_radix(&digits[..end], 16) {
                let target = if negative {
                    address.wrapping_sub(offset)
                } else {
                    address.wrapping_add(offset)
                };
                let tail = digits[end..].to_string();
                text = format!("{}0x{target:x}{tail}", &text[..at]);
            }
        }
    }
    text
}

/// A VAX instruction in GNU's syntax.
fn vax(bytes: &[u8], address: u64) -> Option<(usize, String)> {
    use vax_disassembler::ReadMacro32;
    let mut cursor = std::io::Cursor::new(bytes);
    let instruction = cursor.disassemble().ok()?;
    // The cursor stops at the end of the bytes, so an instruction cut short is an error.
    Some((
        cursor.position() as usize,
        vax_text::gnu(&instruction, address),
    ))
}

/// A Z80 instruction, with `ez80`'s `$1f` hexadecimal written `0x1f`. A relative jump's
/// target is printed as the address it reaches, so the decoder runs at `address`.
fn z80(bytes: &[u8], address: u64) -> Option<(usize, String)> {
    let base = address as u16;
    let mut window = Z80Window { bytes, base };
    let (text, end) = Z80_CPU.with_borrow_mut(|cpu| {
        cpu.state.reg.pc = u32::from(base);
        let text = cpu.disasm_instruction(&mut window);
        let end = cpu.state.reg.pc as u16;
        cpu.state.clear_sz_prefix();
        cpu.state.index = ez80::Reg16::HL;
        (text, end)
    });
    let length = end.wrapping_sub(base) as usize;
    // `ez80` prints an undefined `ED` opcode, which the Z80 runs as two `NOP`s, as
    // `NONINOP`; it is no instruction.
    (length > 0 && length <= bytes.len() && text != "NONINOP")
        .then(|| (length, text.replace('$', "0x")))
}

/// An 8051 instruction. `i8051` writes a branch target as `#0x0123`, the mark of an
/// immediate; the target is an address, so the mark is dropped.
fn i8051(bytes: &[u8], address: u64) -> Option<(usize, String)> {
    let instruction = i8051::Instruction::decode_from_bytes(address as u32, bytes);
    let length = instruction.len();
    if instruction.mnemonic() == i8051::Mnemonic::Unknown || length == 0 || length > bytes.len() {
        return None;
    }
    let mut text = instruction.as_string();
    if instruction.target().is_some()
        && let Some(at) = text.rfind("#0x")
    {
        text.remove(at);
    }
    Some((length, text))
}
