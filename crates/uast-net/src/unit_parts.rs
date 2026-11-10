use crate::UnitWriter;
use uast_core::{AttributeValue, NodeId};

/// What a writer collected, moved out so the builder can be used again.
pub(crate) struct UnitParts {
    pub(crate) header: Vec<NodeId>,
    pub(crate) options: Vec<NodeId>,
    pub(crate) options_range: Option<std::ops::Range<usize>>,
    pub(crate) trailer: Vec<NodeId>,
    pub(crate) messages: Vec<NodeId>,
    pub(crate) attributes: Vec<(String, AttributeValue)>,
}

impl UnitParts {
    pub(crate) fn take(writer: &mut UnitWriter<'_>) -> Self {
        Self {
            header: std::mem::take(&mut writer.header),
            options: std::mem::take(&mut writer.options),
            options_range: writer.options_range.take(),
            trailer: std::mem::take(&mut writer.trailer),
            messages: std::mem::take(&mut writer.messages),
            attributes: std::mem::take(&mut writer.attributes),
        }
    }
}
