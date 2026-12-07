/// `override` or `final` after a member function's parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VirtSpecifier {
    Override,
    Final,
}

impl VirtSpecifier {
    /// The specifier a token spells.
    pub fn from_token(token: &str) -> Option<VirtSpecifier> {
        match token {
            "override" => Some(VirtSpecifier::Override),
            "final" => Some(VirtSpecifier::Final),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            VirtSpecifier::Override => "override",
            VirtSpecifier::Final => "final",
        }
    }
}
