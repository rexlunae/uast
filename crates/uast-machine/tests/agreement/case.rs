use uast_core::AssemblySyntax;

/// One target's fixture and what is known to differ between the two tools.
pub struct Case {
    pub name: &'static str,
    pub isa: &'static str,
    pub syntax: AssemblySyntax,
    /// (decoded, written) mnemonics that name one instruction: an alias one tool
    /// prints and the other does not.
    pub aliases: &'static [(&'static str, &'static str)],
    /// Whether the decoder prints a compressed instruction in its two-address form
    /// (RISC-V `c.add a3, a7`) where the assembler writes the three-address form it
    /// stands for (`add a3, a3, a7`): the destination is also the first source.
    pub two_address: bool,
    /// Encodings the decoder does not read yet, as written in the fixture. Each must
    /// still come back as data, so the list shrinks when the decoder learns one.
    pub gaps: &'static [&'static str],
}
