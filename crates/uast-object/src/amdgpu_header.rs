use uast_core::{AttributeValue, Processor};

/// What an AMDGPU code object's header says about its processor: the processor
/// and the `xnack`, `sramecc` and `generic_version` settings the flags state.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AmdgpuHeader {
    pub(crate) processor: Processor,
    pub(crate) settings: Vec<(String, AttributeValue)>,
}

impl AmdgpuHeader {
    /// The attributes that state it: the `processor` first, then the settings.
    pub(crate) fn attributes(&self) -> Vec<(String, AttributeValue)> {
        let processor = (
            "processor".to_string(),
            AttributeValue::Text(self.processor.as_str().to_string()),
        );
        std::iter::once(processor)
            .chain(self.settings.iter().cloned())
            .collect()
    }
}
