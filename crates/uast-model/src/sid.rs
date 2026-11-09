//! One identifier an SBML model declares.

use crate::sid_kind::SidKind;

/// One identifier in an SBML model's `SId` namespace and the facts its
/// declaration states about it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sid {
    pub(crate) kind: SidKind,
    /// `constant`, stated or defaulted; `None` when Level 3 leaves it out.
    pub(crate) constant: Option<bool>,
    /// A species' `boundaryCondition`.
    pub(crate) boundary: bool,
}
