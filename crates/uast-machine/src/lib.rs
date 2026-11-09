//! Machine code for every instruction set a decoder reads, into the `machine` dialect.
//!
//! [`MachineReader`] decodes bytes into the same node vocabulary the assembly reader
//! builds from text, so a program's binary and its source can be compared.

mod capstone_target;
mod machine_code_error;
mod machine_reader;

pub use capstone_target::CapstoneTarget;
pub use machine_code_error::MachineCodeError;
pub use machine_reader::MachineReader;
