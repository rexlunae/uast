use crate::amdgpu_field::AmdgpuField;

/// An AMDGPU encoding family (SOP2, VOP3, FLAT …): the pattern its first dword
/// matches, where its opcode lies, and what makes an instruction of it longer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AmdgpuFamily {
    /// The family's name, in lower case.
    pub(crate) name: &'static str,
    /// The first dword is of this family when `dword & mask == value`.
    pub(crate) mask: u32,
    pub(crate) value: u32,
    /// The fields whose bits, low field first, make the opcode key.
    pub(crate) key: &'static [AmdgpuField],
    /// The dwords of an instruction before any literal or extension.
    pub(crate) dwords: usize,
    /// The source fields where 255 may call for a 32-bit literal after the
    /// instruction; each opcode says which of them do. The first is where an
    /// extension's value goes.
    pub(crate) sources: &'static [AmdgpuField],
    /// The values of the first source field that add a dword (SDWA, DPP16, DPP8).
    pub(crate) extensions: &'static [u32],
    /// For an image family with non-sequential addresses (NSA): the flag that says an
    /// instruction has them, then the fields (dimension, 16-bit addressing) that,
    /// with the opcode, decide how many dwords they take.
    pub(crate) nsa: &'static [AmdgpuField],
}

impl AmdgpuFamily {
    /// Whether `dword` opens an instruction of this family.
    pub(crate) const fn matches(&self, dword: u32) -> bool {
        dword & self.mask == self.value
    }

    /// The opcode key of the instruction in `dwords`.
    pub(crate) fn key_of(&self, dwords: &[u32]) -> Option<u16> {
        let mut key = 0u32;
        let mut shift = 0;
        for field in self.key {
            key |= field.of(dwords)? << shift;
            shift += field.bits();
        }
        u16::try_from(key).ok()
    }

    /// The extension the first source of the instruction in `dwords` holds (SDWA,
    /// DPP), or 0 for none.
    pub(crate) fn extension_of(&self, dwords: &[u32]) -> u16 {
        self.sources
            .first()
            .and_then(|source| source.of(dwords))
            .filter(|value| self.extensions.contains(value))
            .and_then(|value| u16::try_from(value).ok())
            .unwrap_or(0)
    }

    /// When the instruction in `dwords` has non-sequential addresses, its variant in
    /// the opcode table, `0x100 | the bits of the NSA fields` (`None` inside if they
    /// overflow a key); otherwise `None`.
    pub(crate) fn nsa_variant(&self, dwords: &[u32]) -> Option<Option<u16>> {
        let (flag, fields) = self.nsa.split_first()?;
        if flag.of(dwords)? == 0 {
            return None;
        }
        let mut bits = 0u32;
        let mut shift = 0;
        for field in fields {
            bits |= field.of(dwords)? << shift;
            shift += field.bits();
        }
        Some(u16::try_from(0x100 | bits).ok())
    }
}
