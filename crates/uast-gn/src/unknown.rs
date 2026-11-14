use crate::value::Value;
use std::rc::Rc;

/// What a build asked about the machine and was not told, evaluated for a
/// platform other than the machine's ([`crate::Settings::elsewhere`]): a
/// toolchain probe that failed, an SDK file the checkout does not have,
/// the machine's own checkout settings. Such a value describes the
/// machine, not the code: it may set compiler flags and toolchain paths,
/// but an assert on it does not stop the build, and it is no target's
/// source.
#[derive(Debug, Clone, PartialEq)]
pub struct Unknown {
    /// What was asked, and why there is no answer.
    pub why: Rc<str>,
    /// What this machine answers, when it answers at all (a file is not
    /// there; its checkout is not set up for the platform): what the
    /// build goes on with where it must choose.
    pub machine: Option<Value>,
}
