/// A field of an AMDGPU instruction: `bits` bits at `shift` in its `dword`th dword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AmdgpuField {
    dword: usize,
    shift: u32,
    bits: u32,
}

impl AmdgpuField {
    pub(crate) const fn new(dword: usize, shift: u32, bits: u32) -> Self {
        Self { dword, shift, bits }
    }

    /// The field's value in `dwords`, or `None` when they end before its dword.
    pub(crate) fn of(&self, dwords: &[u32]) -> Option<u32> {
        let word = dwords.get(self.dword)?;
        Some((word >> self.shift) & ((1u32 << self.bits) - 1))
    }

    /// The field's width in bits.
    pub(crate) const fn bits(&self) -> u32 {
        self.bits
    }
}
