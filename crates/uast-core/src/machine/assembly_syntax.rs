use super::MachineError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The spelling an assembly program is written in.
///
/// A syntax is not an instruction set: GNU `as` and LLVM's integrated assembler use one
/// syntax family for dozens of instruction sets, and x86 alone has four syntaxes. What a
/// syntax fixes is lexical — how a comment, an immediate, a register and a memory
/// reference are written — while the instruction set fixes which registers and
/// mnemonics exist. A reader needs both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssemblySyntax {
    /// The GNU assembler's syntax for the instruction set, which LLVM's integrated
    /// assembler also reads and prints. For x86 this is AT&T syntax (`movl $1, %eax`).
    Gnu,
    /// Intel syntax as GNU `as` and LLVM read it after `.intel_syntax noprefix`, and as
    /// Capstone and `objdump -M intel` print it (`mov eax, 1`).
    Intel,
    /// The Netwide Assembler (`mov eax, [ebx]`, `section .text`, `db 1`).
    Nasm,
    /// The Microsoft Macro Assembler (`mov eax, DWORD PTR [ebx]`, `main PROC`).
    Masm,
    /// The WebAssembly text format's instructions, as `wasm-tools print` writes a
    /// function body: one instruction a line, its immediates separated by spaces
    /// (`i32.load offset=8 align=2`, `br_table 0 1 0`), `;;` and `(; … ;)` comments.
    Wat,
    /// SPIR-V assembly as `spirv-dis` prints it and `spirv-as` reads it: an optional
    /// result id and `=`, the opcode, then space-separated operands
    /// (`%5 = OpLoad %float %4 Aligned 4`), with `;` comments.
    Spirv,
    /// Direct3D shader assembly as `fxc` and the D3D disassembler print it: the shader
    /// model first (`ps_4_0`), then one instruction a line with comma-separated
    /// operands (`mul_sat r0.xyz, -r1.xyzx, cb0[2].wwww`), declarations as `dcl_*`
    /// instructions, literals as `l(1.000000, 0, 0, 0)`, and `//` comments.
    Fxc,
}

impl AssemblySyntax {
    /// Every syntax.
    pub const ALL: [Self; 7] = [
        Self::Gnu,
        Self::Intel,
        Self::Nasm,
        Self::Masm,
        Self::Wat,
        Self::Spirv,
        Self::Fxc,
    ];

    /// The spelling used in attributes and configs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gnu => "gnu",
            Self::Intel => "intel",
            Self::Nasm => "nasm",
            Self::Masm => "masm",
            Self::Wat => "wat",
            Self::Spirv => "spirv",
            Self::Fxc => "fxc",
        }
    }
}

impl FromStr for AssemblySyntax {
    type Err = MachineError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|syntax| syntax.name() == value)
            .ok_or_else(|| MachineError(format!("{value:?} is not an assembly syntax")))
    }
}

impl fmt::Display for AssemblySyntax {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::AssemblySyntax;

    #[test]
    fn names_round_trip() {
        for syntax in AssemblySyntax::ALL {
            assert_eq!(syntax.name().parse::<AssemblySyntax>().unwrap(), syntax);
            assert_eq!(
                serde_json::to_string(&syntax).unwrap(),
                format!("\"{syntax}\"")
            );
        }
        assert!("att".parse::<AssemblySyntax>().is_err());
    }
}
