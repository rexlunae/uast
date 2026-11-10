use uast_core::AttributeValue;

/// One instruction a decoder found: its text, which the assembly reader reads, and any
/// attributes the decoder knows that the text does not say.
///
/// A decoder usually finds one instruction at a time, but an IA-64 bundle holds three,
/// which share its sixteen bytes and its address and are told apart by their `slot`.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedSlot {
    /// The instruction as the decoder prints it, in the syntax its target reads.
    pub text: String,
    /// What the decoder adds: an IA-64 instruction's `slot`, `unit` and `stop`.
    pub attributes: Vec<(String, AttributeValue)>,
}

impl DecodedSlot {
    /// An instruction with nothing to add to its text.
    pub fn text(text: String) -> Self {
        Self {
            text,
            attributes: Vec::new(),
        }
    }
}
