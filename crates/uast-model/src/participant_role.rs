/// Which side of a reaction a participant is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ParticipantRole {
    /// A species the reaction consumes.
    Reactant,
    /// A species the reaction produces.
    Product,
    /// A species that affects the reaction without being consumed.
    Modifier,
}

impl ParticipantRole {
    /// The role as the tree attribute names it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Reactant => "reactant",
            Self::Product => "product",
            Self::Modifier => "modifier",
        }
    }
}
