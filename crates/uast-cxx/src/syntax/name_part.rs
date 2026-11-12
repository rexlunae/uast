use super::{TemplateArgument, UnqualifiedName};

/// One part of a qualified name: `vector<int>` in `std::vector<int>::size`.
#[derive(Debug, Clone, PartialEq)]
pub struct NamePart {
    pub name: UnqualifiedName,
    /// Template arguments, when the part is a template-id.
    pub arguments: Option<Vec<TemplateArgument>>,
    /// Whether `template` was written before it (`T::template rebind<U>`).
    pub template_keyword: bool,
    /// Its token.
    pub at: usize,
}
