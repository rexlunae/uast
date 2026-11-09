use super::{Target, Value};
use serde::{Deserialize, Serialize};

/// What an instruction does to the flow of control, when it executes.
///
/// A conditional branch is a [`Jump`](Self::Jump) under the instruction's guard
/// (see [`Effect::guard`](super::Effect::guard)): when the guard is false, control
/// falls through, as it does for any guarded instruction.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlEffect {
    /// Control goes on to the next instruction.
    FallThrough,
    /// Control goes to the target.
    Jump(Target),
    /// Control goes to the target, which is expected to come back to the next
    /// instruction; the transfers save the return address where the ABI keeps it.
    Call(Target),
    /// Control goes back to a caller, at the address given.
    Return(Value),
    /// A system call (`syscall`, `svc`, `ecall`): the system runs, then control
    /// falls through.
    SystemCall,
    /// A breakpoint (`int3`, `brk`, `ebreak`): a debugger runs, then control falls
    /// through.
    Breakpoint,
    /// Execution stops here or faults (`hlt`, `ud2`, `udf`); control does not reach
    /// the next instruction.
    Halt,
}
