/// The kind of clause a Modelica element group is, written as its `clause`
/// attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ModelicaClause {
    Modification,
    Within,
    Import,
    Extends,
    Component,
}

impl ModelicaClause {
    /// The text the `clause` attribute carries.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Modification => "modification",
            Self::Within => "within",
            Self::Import => "import",
            Self::Extends => "extends",
            Self::Component => "component",
        }
    }
}
