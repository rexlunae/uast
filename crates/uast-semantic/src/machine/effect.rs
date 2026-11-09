use super::{ControlEffect, Transfer, Value};
use serde::{Deserialize, Serialize};

/// What an instruction the lifter understands does.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Effect {
    /// The one-bit condition under which the instruction executes (an x86 `jne`, an
    /// Arm `addeq`); when it is false the instruction does nothing and control falls
    /// through. `None` means always.
    pub guard: Option<Value>,
    /// The registers, flags and memory it changes, all at once.
    pub transfers: Vec<Transfer>,
    /// Where control goes next.
    pub control: ControlEffect,
    /// Whether the instruction after this one executes before the control transfer
    /// takes effect (a MIPS branch delay slot).
    pub delay_slot: bool,
}

impl Effect {
    /// Transfers that fall through, unguarded.
    pub fn transfers(transfers: Vec<Transfer>) -> Self {
        Self {
            guard: None,
            transfers,
            control: ControlEffect::FallThrough,
            delay_slot: false,
        }
    }

    /// A control effect with `transfers`, unguarded.
    pub fn control(control: ControlEffect, transfers: Vec<Transfer>) -> Self {
        Self {
            guard: None,
            transfers,
            control,
            delay_slot: false,
        }
    }

    /// The same effect, executing only when `guard` holds.
    pub fn guarded(mut self, guard: Value) -> Self {
        self.guard = Some(guard);
        self
    }
}
