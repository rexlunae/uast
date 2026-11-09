use serde::{Deserialize, Serialize};

/// What a stack slot holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SlotKind {
    /// An argument the caller passed on the stack.
    Parameter,
    /// The return address a call pushed (x86).
    ReturnAddress,
    /// Space the caller reserves for the register arguments (Windows x64's shadow
    /// space, MIPS O32's home slots).
    Home,
    /// A register the prologue saves to give back on return, by name.
    SavedRegister(String),
    /// A local variable, spill or outgoing argument.
    Local,
}
