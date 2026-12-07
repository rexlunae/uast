//! Assembly language for every instruction set, read into the `machine` dialect.
//!
//! [`AssemblyReader`] reads the text of an assembly program — GNU `as` syntax for any
//! instruction set, Intel, NASM and MASM syntax for x86, and the WebAssembly text
//! format's instructions — into the same node vocabulary the machine-code reader builds
//! from bytes, so a program's source and its disassembly can be compared node for node.

mod asm_error;
mod assembly_reader;
mod constant;
mod constant_op;
mod lexicon;
mod piece;
mod precedence;
mod quoting;
#[cfg(test)]
mod reader_tests;
mod reading;
mod register_file;
mod scanner;
mod statement;

pub use asm_error::AsmError;
pub use assembly_reader::AssemblyReader;
pub use lexicon::Lexicon;
pub use precedence::Precedence;
pub use quoting::Quoting;
pub use register_file::RegisterFile;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
