//! Machine code for every instruction set a decoder reads, into the `machine` dialect.
//!
//! [`MachineReader`] decodes bytes into the same node vocabulary the assembly reader
//! builds from text, so a program's binary and its source can be compared; it uses
//! Capstone, and the yaxpeax decoders ([`YaxpeaxTarget`]) for the embedded sets
//! Capstone lacks.
//! [`WasmReader`] and [`SpirvReader`] do the same for WebAssembly and SPIR-V modules;
//! [`SassReader`] locates NVIDIA SASS instruction words, which no decoder reads;
//! [`AmdgpuReader`] finds AMDGPU instructions and their mnemonics by tables taken from
//! LLVM's disassembler.

mod amdgpu_family;
mod amdgpu_field;
mod amdgpu_generation;
mod amdgpu_instruction;
mod amdgpu_reader;
mod amdgpu_tables;
mod capstone_target;
mod machine_code_error;
mod machine_reader;
mod module_survey;
mod sass_reader;
mod spirv_collector;
mod spirv_reader;
mod wasm_reader;
mod yaxpeax_target;

pub use amdgpu_generation::AmdgpuGeneration;
pub use amdgpu_instruction::AmdgpuInstruction;
pub use amdgpu_reader::AmdgpuReader;
pub use capstone_target::CapstoneTarget;
pub use machine_code_error::MachineCodeError;
pub use machine_reader::MachineReader;
pub use sass_reader::SassReader;
pub use spirv_reader::SpirvReader;
pub use wasm_reader::WasmReader;
pub use yaxpeax_target::YaxpeaxTarget;
