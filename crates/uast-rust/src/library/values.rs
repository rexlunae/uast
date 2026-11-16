//! The host's own values: what Rust has that the evaluator's values do not
//! say alone.

use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Scope, Value};
mod rust_string;
pub use rust_string::RustString;
mod reference;
pub use reference::Reference;
mod path_value;
pub use path_value::PathValue;
mod c_str_value;
pub use c_str_value::CStrValue;
mod panic;
pub use panic::Panic;
mod exit;
pub use exit::Exit;
mod io_error;
pub use io_error::IoError;
mod context_error;
pub use context_error::ContextError;
mod exit_status;
pub use exit_status::ExitStatus;
mod cell;
pub use cell::Cell;
mod shared;
pub use shared::Shared;
mod std_enum;
pub use std_enum::StdEnum;
mod std_variant;
pub use std_variant::StdVariant;
mod unknown_default;
pub use unknown_default::UnknownDefault;
