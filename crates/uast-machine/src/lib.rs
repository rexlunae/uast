//! Machine code for every instruction set a decoder reads, into the `machine` dialect.
//!
//! [`MachineReader`] decodes bytes into the same node vocabulary the assembly reader
//! builds from text, so a program's binary and its source can be compared; it uses
//! Capstone, and other decoders ([`CrateTarget`]) for the embedded and older sets
//! Capstone lacks.
//! [`WasmReader`] and [`SpirvReader`] do the same for WebAssembly and SPIR-V modules,
//! [`DxbcReader`] for Direct3D shader containers, [`MetallibReader`] for Metal
//! libraries, and [`BitcodeReader`] for the LLVM bitcode (DXIL, AIR) both carry;
//! [`SassReader`] locates NVIDIA SASS instruction words, which no decoder reads;
//! [`AmdgpuReader`] finds AMDGPU instructions and their mnemonics by tables taken from
//! LLVM's disassembler.

mod abbreviation_op;
mod amdgpu_family;
mod amdgpu_field;
mod amdgpu_generation;
mod amdgpu_instruction;
mod amdgpu_reader;
mod amdgpu_tables;
mod bit_cursor;
mod bitcode_names;
mod bitcode_reader;
mod bitcode_record;
mod bitcode_walk;
mod block_info;
mod capstone_target;
mod crate_target;
mod decoded_slot;
mod dxbc_reader;
mod machine_code_error;
mod machine_reader;
mod metal_region;
mod metallib_reader;
mod module_survey;
mod processor_features;
mod sass_reader;
mod spirv_collector;
mod spirv_reader;
mod vax_text;
mod wasm_reader;
mod z80_window;

pub use amdgpu_generation::AmdgpuGeneration;
pub use amdgpu_instruction::AmdgpuInstruction;
pub use amdgpu_reader::AmdgpuReader;
pub use bitcode_reader::BitcodeReader;
pub use capstone_target::CapstoneTarget;
pub use crate_target::CrateTarget;
pub use decoded_slot::DecodedSlot;
pub use dxbc_reader::DxbcReader;
pub use machine_code_error::MachineCodeError;
pub use machine_reader::MachineReader;
pub use metallib_reader::MetallibReader;
pub use sass_reader::SassReader;
pub use spirv_reader::SpirvReader;
pub use wasm_reader::WasmReader;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
