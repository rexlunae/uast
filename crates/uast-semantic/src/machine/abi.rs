use serde::{Deserialize, Serialize};
use uast_core::InstructionSet;

/// A calling convention: where a function finds its arguments, leaves its result,
/// and which registers it must preserve.
///
/// Registers are named as the lifter names whole registers (`rdi`, `x0`, `r13`, and
/// RISC-V's and MIPS's numbered `x10` and `r4`), so they compare directly with the
/// registers in lifted transfers. Only integer registers are listed: the lifting
/// tables cover the integer subset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Abi {
    /// The System V AMD64 ABI (Linux, BSD, macOS on x86-64).
    SystemV,
    /// The Microsoft x64 convention.
    WindowsX64,
    /// i386 `cdecl`: every argument on the stack.
    Cdecl,
    /// The Arm 64-bit procedure call standard.
    Aapcs64,
    /// The Arm 32-bit procedure call standard, for Arm and Thumb.
    Aapcs32,
    /// The RISC-V integer calling convention (`ilp32` and `lp64`).
    RiscV,
    /// MIPS O32.
    MipsO32,
    /// MIPS N64.
    MipsN64,
}

const fn names(list: &'static [&'static str]) -> &'static [&'static str] {
    list
}

impl Abi {
    /// The usual convention of `isa` outside Windows, when there is one here.
    pub fn of(isa: InstructionSet) -> Option<Self> {
        Some(match isa {
            InstructionSet::X86_64 => Self::SystemV,
            InstructionSet::X86 => Self::Cdecl,
            InstructionSet::AARCH64 => Self::Aapcs64,
            InstructionSet::ARM | InstructionSet::THUMB => Self::Aapcs32,
            InstructionSet::RISCV32 | InstructionSet::RISCV64 => Self::RiscV,
            InstructionSet::MIPS => Self::MipsO32,
            InstructionSet::MIPS64 => Self::MipsN64,
            _ => return None,
        })
    }

    /// The registers that carry integer arguments, in order.
    pub fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::SystemV => names(&["rdi", "rsi", "rdx", "rcx", "r8", "r9"]),
            Self::WindowsX64 => names(&["rcx", "rdx", "r8", "r9"]),
            Self::Cdecl => names(&[]),
            Self::Aapcs64 => names(&["x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7"]),
            Self::Aapcs32 => names(&["r0", "r1", "r2", "r3"]),
            Self::RiscV => names(&["x10", "x11", "x12", "x13", "x14", "x15", "x16", "x17"]),
            Self::MipsO32 => names(&["r4", "r5", "r6", "r7"]),
            Self::MipsN64 => names(&["r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11"]),
        }
    }

    /// The register an integer result comes back in.
    pub fn result(self) -> &'static str {
        match self {
            Self::SystemV | Self::WindowsX64 => "rax",
            Self::Cdecl => "eax",
            Self::Aapcs64 => "x0",
            Self::Aapcs32 => "r0",
            Self::RiscV => "x10",
            Self::MipsO32 | Self::MipsN64 => "r2",
        }
    }

    /// The registers a call may change, besides the flags.
    pub fn caller_saved(self) -> &'static [&'static str] {
        match self {
            Self::SystemV => names(&["rax", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11"]),
            Self::WindowsX64 => names(&["rax", "rcx", "rdx", "r8", "r9", "r10", "r11"]),
            Self::Cdecl => names(&["eax", "ecx", "edx"]),
            Self::Aapcs64 => names(&[
                "x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11", "x12",
                "x13", "x14", "x15", "x16", "x17", "x18", "x30",
            ]),
            Self::Aapcs32 => names(&["r0", "r1", "r2", "r3", "r12", "r14"]),
            Self::RiscV => names(&[
                "x1", "x5", "x6", "x7", "x10", "x11", "x12", "x13", "x14", "x15", "x16", "x17",
                "x28", "x29", "x30", "x31",
            ]),
            Self::MipsO32 | Self::MipsN64 => names(&[
                "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "r12", "r13",
                "r14", "r15", "r24", "r25", "r31", "hi", "lo",
            ]),
        }
    }

    /// The registers a function must give back as it found them, including the
    /// frame pointer and the return address register, which a prologue saves.
    pub fn preserved(self) -> &'static [&'static str] {
        match self {
            Self::SystemV => names(&["rbx", "rbp", "r12", "r13", "r14", "r15"]),
            Self::WindowsX64 => names(&["rbx", "rbp", "rdi", "rsi", "r12", "r13", "r14", "r15"]),
            Self::Cdecl => names(&["ebx", "esi", "edi", "ebp"]),
            Self::Aapcs64 => names(&[
                "x19", "x20", "x21", "x22", "x23", "x24", "x25", "x26", "x27", "x28", "x29", "x30",
            ]),
            Self::Aapcs32 => names(&["r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "r14"]),
            Self::RiscV => names(&[
                "x1", "x8", "x9", "x18", "x19", "x20", "x21", "x22", "x23", "x24", "x25", "x26",
                "x27",
            ]),
            Self::MipsO32 | Self::MipsN64 => names(&[
                "r16", "r17", "r18", "r19", "r20", "r21", "r22", "r23", "r28", "r30", "r31",
            ]),
        }
    }

    /// The stack pointer.
    pub fn stack_pointer(self) -> &'static str {
        match self {
            Self::SystemV | Self::WindowsX64 => "rsp",
            Self::Cdecl => "esp",
            Self::Aapcs64 => "sp",
            Self::Aapcs32 => "r13",
            Self::RiscV => "x2",
            Self::MipsO32 | Self::MipsN64 => "r29",
        }
    }

    /// Where the first stack argument sits, in bytes above the stack pointer on
    /// entry: past the return address a call pushed (x86), and past the space the
    /// caller reserves for the register arguments (Windows x64, MIPS O32).
    pub fn stack_arguments(self) -> i64 {
        match self {
            Self::SystemV => 8,
            Self::WindowsX64 => 40,
            Self::Cdecl => 4,
            Self::MipsO32 => 16,
            Self::Aapcs64 | Self::Aapcs32 | Self::RiscV | Self::MipsN64 => 0,
        }
    }

    /// How many bytes at the stack pointer on entry hold the return address a call
    /// pushed: x86's word, and nothing where calls leave it in a register.
    pub fn return_address_bytes(self) -> i64 {
        match self {
            Self::SystemV | Self::WindowsX64 => 8,
            Self::Cdecl => 4,
            _ => 0,
        }
    }

    /// Whether the instruction set has condition flags a call may change.
    pub fn has_flags(self) -> bool {
        matches!(
            self,
            Self::SystemV | Self::WindowsX64 | Self::Cdecl | Self::Aapcs64 | Self::Aapcs32
        )
    }
}
