/// The section of a class definition a block is, written as its `section`
/// attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ModelicaSection {
    Public,
    Protected,
    Equation,
    Algorithm,
    InitialEquation,
    InitialAlgorithm,
    External,
}

impl ModelicaSection {
    /// The text the `section` attribute carries.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Protected => "protected",
            Self::Equation => "equation",
            Self::Algorithm => "algorithm",
            Self::InitialEquation => "initial equation",
            Self::InitialAlgorithm => "initial algorithm",
            Self::External => "external",
        }
    }

    /// Whether the section holds statements rather than equations.
    pub(crate) const fn is_algorithm(self) -> bool {
        matches!(self, Self::Algorithm | Self::InitialAlgorithm)
    }
}
