/// An explicit assumption made while realizing an otherwise ambiguous source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealizationAssumption {
    /// An omitted subject is "it", and its ordinal predicate is singular and definite.
    SingularItAndDefiniteOrdinal,
}

impl std::fmt::Display for RealizationAssumption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SingularItAndDefiniteOrdinal => f.write_str(
                "assumed omitted subject is 'it' and ordinal noun is singular and definite",
            ),
        }
    }
}
