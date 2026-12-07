//! Executables, libraries and object files, read into the `object` dialect.
//!
//! [`ObjectReader`] reads ELF, PE/COFF, Mach-O and XCOFF files, static libraries
//! and Mach-O universal binaries through the [`object`] crate. Each file becomes an
//! `Image` naming its format, processor and byte order. Its code sections are decoded
//! into the `machine` dialect by [`uast_machine::MachineReader`] and labelled with
//! the symbol table, so a binary reads as the program it holds.

mod amdgpu;
mod amdgpu_header;
mod code_run;
#[cfg(test)]
mod cuda_tests;
mod fatbin;
mod header;
mod image_reading;
mod object_error;
mod object_format;
mod object_reader;
#[cfg(test)]
mod object_reader_tests;
mod processor_notes;
mod symbol_table;

pub use object_error::ObjectError;
pub use object_reader::ObjectReader;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
