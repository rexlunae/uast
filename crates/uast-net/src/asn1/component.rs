use super::{Schema, Tag};

/// One named component of a SEQUENCE, or one alternative of a CHOICE: its
/// tag, when the schema fixes one, and how its contents read.
#[derive(Debug, Clone, Copy)]
pub struct Component {
    pub name: &'static str,
    /// The tag that picks this component; `None` takes whatever element
    /// comes, for an untagged CHOICE or ANY.
    pub tag: Option<Tag>,
    pub schema: &'static Schema,
    pub optional: bool,
}

impl Component {
    /// A component that is always present.
    pub const fn new(name: &'static str, tag: Tag, schema: &'static Schema) -> Self {
        Self {
            name,
            tag: Some(tag),
            schema,
            optional: false,
        }
    }

    /// A component marked OPTIONAL or DEFAULT.
    pub const fn optional(name: &'static str, tag: Tag, schema: &'static Schema) -> Self {
        Self {
            name,
            tag: Some(tag),
            schema,
            optional: true,
        }
    }

    /// A component whose tag the schema does not fix: an untagged CHOICE, or
    /// ANY.
    pub const fn untagged(name: &'static str, schema: &'static Schema) -> Self {
        Self {
            name,
            tag: None,
            schema,
            optional: false,
        }
    }

    /// Whether an element tagged `tag` is this component.
    pub fn takes(&self, tag: Tag) -> bool {
        self.tag.is_none_or(|own| own == tag)
    }
}
