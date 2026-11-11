//! How much stack the evaluator has left, on the thread's own stack, on a
//! segment it grew, or on a generator's stack.
//!
//! The evaluator recurses as deeply as the program does, taking a new
//! segment whenever little is left. Generators run on stacks of their own,
//! which the thread's own limit knows nothing of, so the limit is kept
//! here and switched with the stack.

use std::cell::Cell;

/// How much stack is left when the evaluator takes more, and how much more.
pub(crate) const RED_ZONE: usize = 256 * 1024;
pub(crate) const STACK_GROWTH: usize = 4 * 1024 * 1024;

thread_local! {
    /// The lowest address the running stack may reach, once the evaluator
    /// has moved off the thread's own stack; `None` while it is on it.
    static LIMIT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// The limit in effect, to keep while another stack runs.
pub(crate) fn limit() -> Option<usize> {
    LIMIT.with(Cell::get)
}

/// Makes `limit` the one in effect, giving back the one that was.
pub(crate) fn replace_limit(limit: Option<usize>) -> Option<usize> {
    LIMIT.with(|l| l.replace(limit))
}

/// Puts a limit back when dropped, even when unwinding.
struct Restore(Option<usize>);

impl Drop for Restore {
    fn drop(&mut self) {
        replace_limit(self.0);
    }
}

/// Runs `f`, on a new segment of stack when little is left.
pub(crate) fn guarded<R>(f: impl FnOnce() -> R) -> R {
    let here = psm::stack_pointer() as usize;
    let room = match limit() {
        Some(limit) => here.saturating_sub(limit),
        None => stacker::remaining_stack().unwrap_or(0),
    };
    if room >= RED_ZONE {
        return f();
    }
    stacker::grow(STACK_GROWTH, || {
        // The segment starts just above here; leave what its own setup
        // took out of the count.
        let here = psm::stack_pointer() as usize;
        let _restore = Restore(replace_limit(Some(
            here.saturating_sub(STACK_GROWTH - 64 * 1024),
        )));
        f()
    })
}
