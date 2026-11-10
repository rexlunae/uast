#[allow(unused_imports)]
use super::*;

/// Where `break` and `continue` go inside a loop or switch.
pub(crate) struct Target {
    pub(crate) break_label: String,
    /// `None` for a switch: `continue` passes through it to the loop outside.
    pub(crate) continue_label: Option<String>,
    /// Whether a `continue` reached this target, so the loop needs its wrapper.
    pub(crate) continued: bool,
}
