//! Lifting machine code: what each instruction of a `machine` dialect tree does, as
//! register transfers over fixed-width bit-vectors, flags and memory (plan step L1).
//!
//! The results sit beside the lossless tree, referring to its `Instruction` nodes by
//! [`NodeId`](uast_core::NodeId), as [`Analysis`](crate::Analysis) does for scalar
//! programs. Control flow, data flow and structuring build on them.

mod aarch64;
mod arm;
mod behaviour;
mod bit_op;
mod comparison;
mod control_effect;
mod effect;
mod flag;
mod flags;
mod instruction_semantics;
mod instruction_view;
mod isa_semantics;
mod lift_error;
mod lifted_program;
mod location;
mod machine_lifter;
mod memory_operand;
mod mips;
mod opaque_effect;
mod operand;
mod register_ref;
mod riscv;
mod shift_kind;
mod target;
mod transfer;
mod unary_bit_op;
mod value;
mod x86;

#[cfg(test)]
mod tests;

use aarch64::AArch64;
use arm::Arm;
pub use behaviour::Behaviour;
pub use bit_op::BitOp;
pub use comparison::Comparison;
pub use control_effect::ControlEffect;
pub use effect::Effect;
pub use flag::Flag;
pub use instruction_semantics::InstructionSemantics;
use instruction_view::InstructionView;
use isa_semantics::IsaSemantics;
pub use lift_error::LiftError;
pub use lifted_program::LiftedProgram;
pub use location::Location;
pub use machine_lifter::MachineLifter;
use memory_operand::MemoryOperand;
use mips::Mips;
pub use opaque_effect::OpaqueEffect;
use operand::Operand;
pub use register_ref::RegisterRef;
use riscv::RiscV;
use shift_kind::ShiftKind;
pub use target::Target;
pub use transfer::Transfer;
pub use unary_bit_op::UnaryBitOp;
pub use value::Value;
use x86::X86;
