//! What an SBML identifier names.

/// What an identifier in an SBML model's `SId` namespace names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidKind {
    Compartment,
    Species,
    Parameter,
    SpeciesReference,
    Reaction,
    Function,
    Event,
}

impl SidKind {
    /// Whether a rule, initial assignment or event assignment may set it.
    pub(crate) const fn assignable(self) -> bool {
        matches!(
            self,
            Self::Compartment | Self::Species | Self::Parameter | Self::SpeciesReference
        )
    }
}
