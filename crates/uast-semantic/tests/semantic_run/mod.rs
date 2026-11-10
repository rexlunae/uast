//! A small interpreter for semantic programs, to check that a translation computes
//! what the machine code it came from does.

mod interpreter;
mod printer;
mod run_value;
mod signal;

pub use interpreter::Interpreter;
pub use printer::Printer;
pub use run_value::RunValue;
