//! One stage of a tokenizer's pipeline.

use serde::{Deserialize, Serialize};

use crate::TokenizerComponentKind;

/// One component of the pipeline that normalizes, splits, post-processes or decodes.
///
/// A component is its kind, the parameters that kind takes, and — for a `Sequence` — the stages it
/// holds. The parameters stay text pairs because they are *open* data: `Replace` takes a pattern and
/// a content, `ByteLevel` takes flags, and which of those a kind uses is the kind's business rather
/// than something a reader should enumerate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenizerComponent {
    /// The stage, as the document names it.
    pub kind: TokenizerComponentKind,
    /// The parameters this component was given, in the order the document writes them.
    pub parameters: Vec<(String, String)>,
    /// The stages a `Sequence` holds, in order.
    pub children: Vec<TokenizerComponent>,
}

impl TokenizerComponent {
    /// The parameters as the document's own text, joined for a message.
    pub fn parameter(&self, name: &str) -> Option<&str> {
        self.parameters
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// How many components the stage holds, counting itself.
    pub fn stages(&self) -> usize {
        1 + self
            .children
            .iter()
            .map(TokenizerComponent::stages)
            .sum::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerComponent;
    use crate::TokenizerComponentKind;

    #[test]
    fn a_sequence_counts_the_stages_it_holds() {
        let pipeline = TokenizerComponent {
            kind: TokenizerComponentKind::Sequence,
            parameters: Vec::new(),
            children: vec![
                TokenizerComponent {
                    kind: TokenizerComponentKind::Nfkc,
                    parameters: Vec::new(),
                    children: Vec::new(),
                },
                TokenizerComponent {
                    kind: TokenizerComponentKind::Replace,
                    parameters: vec![
                        ("pattern".to_string(), " ".to_string()),
                        ("content".to_string(), "\u{2581}".to_string()),
                    ],
                    children: Vec::new(),
                },
            ],
        };

        assert_eq!(pipeline.stages(), 3);
        assert_eq!(pipeline.children[1].parameter("content"), Some("\u{2581}"));
        assert_eq!(pipeline.children[1].parameter("missing"), None);
    }
}
