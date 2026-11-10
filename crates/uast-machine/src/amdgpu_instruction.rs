/// One AMDGPU instruction as the decoding tables read it: its encoding family, its
/// mnemonic as LLVM prints it, and how many dwords it takes with its literal or
/// extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AmdgpuInstruction {
    /// The encoding family, in lower case: `sop2`, `vop3`, `flat` …
    pub family: &'static str,
    /// The mnemonic, or for a dual-issue VOPD instruction both, as `a :: b`.
    pub mnemonic: &'static str,
    /// The dwords the instruction takes.
    pub dwords: usize,
}
