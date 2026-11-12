use super::TemplateKind;

/// What a name declared in a scope is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Meaning {
    pub ty: bool,
    pub value: bool,
    pub template: Option<TemplateKind>,
    pub namespace: bool,
}

impl Meaning {
    pub fn is_type(&self) -> bool {
        (self.ty && !self.value) || self.template == Some(TemplateKind::Type)
    }
}
