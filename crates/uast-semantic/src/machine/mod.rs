//! Lifting machine code: what each instruction of a `machine` dialect tree does, as
//! register transfers over fixed-width bit-vectors, flags and memory (plan step L1).
//!
//! The results sit beside the lossless tree, referring to its `Instruction` nodes by
//! [`NodeId`](uast_core::NodeId), as [`Analysis`](crate::Analysis) does for scalar
//! programs. [`ControlFlowGraph`] groups them into basic blocks and functions (L2);
//! [`DataFlow`] gives each function SSA definitions, stack slots, parameters and a
//! result (L3); [`Structure`] arranges each function's blocks into conditionals and
//! loops (L4); [`MachineTranslation`] makes a semantic program of them (L5).

mod aarch64;
mod abi;
mod arm;
mod arm_condition;
mod basic_block;
mod behaviour;
mod bit_op;
mod block_id;
mod call_site;
mod comparison;
mod control_effect;
mod control_flow_graph;
mod data_flow;
mod data_globals;
mod data_layout;
mod definition;
mod definition_id;
mod definition_site;
mod destination;
mod dominator_tree;
mod edge;
mod edge_kind;
mod effect;
mod expression_builder;
mod flag;
mod flags;
mod flow_step;
mod function;
mod instruction_semantics;
mod instruction_view;
mod isa_semantics;
mod lane_op;
mod lift_error;
mod lifted_program;
mod location;
mod machine_lifter;
mod machine_translation;
mod memory_operand;
mod mips;
mod natural_loop;
mod opaque_effect;
mod operand;
mod phi_operand;
mod place;
mod program_layout;
mod region;
mod register_ref;
mod riscv;
mod shift_kind;
mod slot_kind;
mod ssa_builder;
mod stack_offsets;
mod stack_slot;
mod storage;
mod structure;
mod structure_step;
mod structurer;
mod target;
mod transfer;
mod translation_error;
mod translator;
mod unary_bit_op;
mod use_kind;
mod use_site;
mod value;
mod x86;
mod x86_condition;

#[cfg(test)]
mod data_flow_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod structure_tests;
#[cfg(test)]
mod tests;

use aarch64::AArch64;
pub use abi::Abi;
use arm::Arm;
use arm_condition::ArmCondition;
pub use basic_block::BasicBlock;
pub use behaviour::Behaviour;
pub use bit_op::BitOp;
pub use block_id::BlockId;
pub use call_site::CallSite;
pub use comparison::Comparison;
pub use control_effect::ControlEffect;
pub use control_flow_graph::ControlFlowGraph;
pub use data_flow::DataFlow;
pub use definition::Definition;
pub use definition_id::DefinitionId;
pub use definition_site::DefinitionSite;
pub use destination::Destination;
pub use dominator_tree::DominatorTree;
pub use edge::Edge;
pub use edge_kind::EdgeKind;
pub use effect::Effect;
pub use flag::Flag;
use flow_step::FlowStep;
pub use function::Function;
pub use instruction_semantics::InstructionSemantics;
use instruction_view::InstructionView;
use isa_semantics::IsaSemantics;
pub use lane_op::LaneOp;
pub use lift_error::LiftError;
pub use lifted_program::LiftedProgram;
pub use location::Location;
pub use machine_lifter::MachineLifter;
pub use machine_translation::MachineTranslation;
use memory_operand::MemoryOperand;
use mips::Mips;
pub use natural_loop::NaturalLoop;
pub use opaque_effect::OpaqueEffect;
use operand::Operand;
pub use phi_operand::PhiOperand;
use place::Place;
use program_layout::ProgramLayout;
pub use region::Region;
pub use register_ref::RegisterRef;
use riscv::RiscV;
use shift_kind::ShiftKind;
pub use slot_kind::SlotKind;
use ssa_builder::SsaBuilder;
use stack_offsets::StackOffsets;
pub use stack_slot::StackSlot;
pub use storage::Storage;
pub use structure::Structure;
use structure_step::StructureStep;
use structurer::Structurer;
pub use target::Target;
pub use transfer::Transfer;
pub use translation_error::TranslationError;
use translator::Translator;
pub use unary_bit_op::UnaryBitOp;
pub use use_kind::UseKind;
pub use use_site::UseSite;
pub use value::Value;
use x86::X86;
use x86_condition::X86Condition;
