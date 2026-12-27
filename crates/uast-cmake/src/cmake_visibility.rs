/// The visibility a CMake property is attached with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmakeVisibility {
    Private,
    Public,
    Interface,
}

impl CmakeVisibility {
    /// The visibility a keyword names, if it is one.
    pub(crate) fn from_keyword(keyword: &str) -> Option<Self> {
        match keyword.to_ascii_uppercase().as_str() {
            "PRIVATE" => Some(Self::Private),
            "PUBLIC" => Some(Self::Public),
            "INTERFACE" => Some(Self::Interface),
            _ => None,
        }
    }

    /// Whether dependents of the target inherit the property.
    pub(crate) fn is_usage_requirement(self) -> bool {
        matches!(self, Self::Public | Self::Interface)
    }

    /// Whether the target itself compiles with the property.
    pub(crate) fn applies_to_self(self) -> bool {
        matches!(self, Self::Private | Self::Public)
    }
}
