use crate::Host;

/// A host that supplies nothing: no built-ins, no modules, no members.
#[derive(Debug, Default, Clone, Copy)]
pub struct BareHost;

impl Host for BareHost {}
