use uast_core::{AssemblySyntax, InstructionSet};

/// An instruction set Capstone does not decode, read through a decoder of the yaxpeax
/// project instead (plan step M5).
///
/// Each decoder reads one instruction from the bytes before it and prints it in the
/// manufacturer's notation, which the assembly reader then reads, as it reads
/// Capstone's text. The decoders are the crates `yaxpeax-avr`, `-msp430`, `-sm83`
/// (the Game Boy's CPU), `-pic18`, `-m16c`, `-rx` and `-hexagon`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YaxpeaxTarget {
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

impl YaxpeaxTarget {
    /// The decoder for `isa`, if a yaxpeax crate reads it.
    pub fn of(isa: InstructionSet) -> Option<Self> {
        Some(match isa.as_str() {
            "avr" => Self::Avr,
            "msp430" => Self::Msp430,
            "sm83" => Self::Sm83,
            "pic" => Self::Pic18,
            "m16c" => Self::M16c,
            "rx" => Self::Rx,
            "hexagon" => Self::Hexagon,
            _ => return None,
        })
    }

    /// The syntax the decoder prints, which the assembly reader reads.
    pub const fn syntax(self) -> AssemblySyntax {
        AssemblySyntax::Gnu
    }

    /// The instruction `bytes` open with: its length in bytes and its text, or `None`
    /// when they do not decode.
    pub fn decode(self, bytes: &[u8]) -> Option<(usize, String)> {
        match self {
            Self::Avr => decode_with!(yaxpeax_avr::AVR, yaxpeax_arch_02, bytes),
            Self::Msp430 => decode_with!(yaxpeax_msp430::MSP430, yaxpeax_arch, bytes),
            Self::Sm83 => decode_with!(yaxpeax_sm83::SM83, yaxpeax_arch_02, bytes),
            Self::Pic18 => decode_with!(yaxpeax_pic18::PIC18, yaxpeax_arch_02, bytes),
            Self::M16c => decode_with!(yaxpeax_m16c::M16C, yaxpeax_arch_02, bytes),
            Self::Rx => decode_with!(yaxpeax_rx::RX, yaxpeax_arch_02, bytes),
            Self::Hexagon => decode_with!(yaxpeax_hexagon::Hexagon, yaxpeax_arch, bytes),
        }
    }

    /// How many bytes to pass over when `bytes` do not decode, to where an
    /// instruction may start: the smallest instruction, or for Hexagon the rest of
    /// the packet, whose last word says so in its parse bits (bits 14 and 15, `11`
    /// or a duplex's `00`).
    pub fn skip(self, bytes: &[u8]) -> usize {
        let step = match self {
            Self::Sm83 | Self::M16c | Self::Rx => 1,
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
