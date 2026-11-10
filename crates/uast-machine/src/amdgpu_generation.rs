use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::amdgpu_family::AmdgpuFamily;
use crate::amdgpu_instruction::AmdgpuInstruction;
use crate::amdgpu_tables::{GFX9_FAMILIES, GFX9_OPCODES, GFX11_FAMILIES, GFX11_OPCODES};

/// An AMDGPU generation whose machine code the decoding tables read.
///
/// The tables are LLVM 18's: `tests/fixtures/amdgpu.py` puts each opcode of each
/// encoding family to its disassembler for one processor of the generation (gfx90a,
/// gfx1100) and keeps the mnemonic it prints and the dwords it reads. The other
/// processors of a generation share its encodings, though a few name an opcode
/// differently or lack it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AmdgpuGeneration {
    /// GFX9: Vega and CDNA (`gfx900` to `gfx950`, `gfx9-generic`, `gfx9-4-generic`),
    /// read with gfx90a's tables.
    Gfx9,
    /// GFX11: RDNA 3 (`gfx1100` to `gfx1153`, `gfx11-generic`), read with gfx1100's.
    Gfx11,
}

/// An opcode's mnemonic, the dwords it always adds and the mask of its sources that
/// take a literal, by family, key and variant.
type Opcodes = HashMap<(&'static str, u16, u16), (&'static str, u8, u8)>;

impl AmdgpuGeneration {
    /// The generation of the processor LLVM names `processor` (`gfx90a`,
    /// `gfx11-generic`), if the tables read it.
    pub fn of_processor(processor: &str) -> Option<Self> {
        let number = processor.strip_prefix("gfx")?;
        // A generic target (`gfx9-generic`, `gfx9-4-generic`) names its generation
        // before the first dash.
        if number.len() == 3 && number.starts_with('9') || number.starts_with("9-") {
            Some(Self::Gfx9)
        } else if number.starts_with("11") {
            Some(Self::Gfx11)
        } else {
            None
        }
    }

    fn families(self) -> &'static [AmdgpuFamily] {
        match self {
            Self::Gfx9 => GFX9_FAMILIES,
            Self::Gfx11 => GFX11_FAMILIES,
        }
    }

    fn opcodes(self) -> &'static Opcodes {
        static GFX9: OnceLock<Opcodes> = OnceLock::new();
        static GFX11: OnceLock<Opcodes> = OnceLock::new();
        let (cell, rows) = match self {
            Self::Gfx9 => (&GFX9, GFX9_OPCODES),
            Self::Gfx11 => (&GFX11, GFX11_OPCODES),
        };
        cell.get_or_init(|| {
            rows.iter()
                .map(|&(family, key, variant, name, extra, literals)| {
                    ((family, key, variant), (name, extra, literals))
                })
                .collect()
        })
    }

    /// The instruction `dwords` open with, or `None` when its family or opcode is not
    /// in the tables or the dwords end before it does.
    ///
    /// Its length is the family's dwords, one more when the first source holds an
    /// extension's value (SDWA, DPP) and one more for a literal, which the opcode itself
    /// (`v_fmaak_f32`) or 255 in a source that takes one calls for; sources share one
    /// literal. An image instruction with non-sequential addresses (NSA) takes the
    /// dwords its opcode, dimension and 16-bit addressing give it.
    pub fn decode(self, dwords: &[u32]) -> Option<AmdgpuInstruction> {
        let first = *dwords.first()?;
        let family = self
            .families()
            .iter()
            .find(|family| family.matches(first))?;
        let key = family.key_of(dwords)?;
        let opcodes = self.opcodes();
        let (mnemonic, length) = if let Some(variant) = family.nsa_variant(dwords) {
            let &(mnemonic, extra, _) = opcodes.get(&(family.name, key, variant?))?;
            (mnemonic, family.dwords + usize::from(extra))
        } else {
            let extension = family.extension_of(dwords);
            // An opcode with no source (`v_nop`) reads no extension: its plain form is
            // the instruction.
            let (extension, &(mnemonic, extra, literals)) =
                match opcodes.get(&(family.name, key, extension)) {
                    Some(found) => (extension, found),
                    None => (0, opcodes.get(&(family.name, key, 0))?),
                };
            let literal = family.sources.iter().enumerate().any(|(index, source)| {
                literals & (1 << index) != 0 && source.of(dwords) == Some(255)
            });
            let length = family.dwords
                + usize::from(extension != 0)
                + usize::from(extra).max(usize::from(literal));
            (mnemonic, length)
        };
        (length <= dwords.len()).then_some(AmdgpuInstruction {
            family: family.name,
            mnemonic,
            dwords: length,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::AmdgpuGeneration;

    #[test]
    fn a_processor_names_its_generation() {
        for (processor, generation) in [
            ("gfx900", Some(AmdgpuGeneration::Gfx9)),
            ("gfx90a", Some(AmdgpuGeneration::Gfx9)),
            ("gfx9-generic", Some(AmdgpuGeneration::Gfx9)),
            ("gfx9-4-generic", Some(AmdgpuGeneration::Gfx9)),
            ("gfx1100", Some(AmdgpuGeneration::Gfx11)),
            ("gfx11-generic", Some(AmdgpuGeneration::Gfx11)),
            ("gfx1030", None),
            ("gfx10-3-generic", None),
            ("gfx803", None),
            ("sm_70", None),
        ] {
            assert_eq!(
                AmdgpuGeneration::of_processor(processor),
                generation,
                "{processor}"
            );
        }
    }
}
