//! Which stage of a pipeline a component is.

use serde::{Deserialize, Serialize};

/// The kind of a pipeline component.
///
/// The stages of a `tokenizer.json` are a closed set of the components its library ships —
/// `Sequence`, `ByteLevel`, `Replace`, `Metaspace`, `TemplateProcessing` and the rest — and the set
/// is a type because the name *is* the behaviour: a reader that treated `ByteLevel` as an arbitrary
/// string would have no way to know it maps bytes to visible characters.
///
/// The format is also extensible: the library lets an application register its own component, which
/// serializes under its own class name. That case is kept rather than refused, because a document
/// naming a component this reader does not know is still a document whose other facts are readable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenizerComponentKind {
    /// A list of components, applied in order.
    Sequence,
    /// The byte-level alphabet: bytes mapped to printable characters.
    ByteLevel,
    /// A literal replacement, such as the space to `▁` that SentencePiece makes.
    Replace,
    /// SentencePiece's `▁`-prefixed pieces.
    Metaspace,
    /// Splitting on runs of whitespace.
    Whitespace,
    /// Splitting on a pattern, which is how a tokenizer separates digits from letters.
    Split,
    /// Splitting digits from everything else.
    Digits,
    /// Splitting punctuation from everything else.
    Punctuation,
    /// Splitting on the pre-tokenizer a BERT-family model uses.
    BertPreTokenizer,
    /// Lower-casing.
    Lowercase,
    /// Unicode NFC normalization.
    Nfc,
    /// Unicode NFD normalization.
    Nfd,
    /// Unicode NFKC normalization.
    Nfkc,
    /// Unicode NFKD normalization.
    Nfkd,
    /// Dropping the given characters.
    Strip,
    /// Prefixing a word with a marker.
    Prepend,
    /// Keeping bytes that have no character as fallback tokens.
    ByteFallback,
    /// Joining tokens without a separator.
    Fuse,
    /// Undoing the byte-level alphabet at decode time.
    ByteLevelDecoder,
    /// Special tokens placed around the text, as a chat template's turn markers are.
    TemplateProcessing,
    /// BERT's `[CLS] … [SEP]` post-processor.
    BertProcessing,
    /// RoBERTa's `<s> … </s>` post-processor, with its offsets.
    RobertaProcessing,
    /// A component the application registered under its own name.
    Other(String),
}

impl TokenizerComponentKind {
    /// The kind a document's `type` names.
    pub fn of_name(name: &str) -> Self {
        Self::known(name).unwrap_or_else(|| Self::Other(name.to_string()))
    }

    /// The kind a document's `type` names, when it is one this reader knows.
    pub fn known(name: &str) -> Option<Self> {
        Some(match name {
            "Sequence" => Self::Sequence,
            "ByteLevel" => Self::ByteLevel,
            "Replace" => Self::Replace,
            "Metaspace" => Self::Metaspace,
            "Whitespace" => Self::Whitespace,
            "Split" => Self::Split,
            "Digits" => Self::Digits,
            "Punctuation" => Self::Punctuation,
            "BertPreTokenizer" => Self::BertPreTokenizer,
            "Lowercase" => Self::Lowercase,
            "NFC" => Self::Nfc,
            "NFD" => Self::Nfd,
            "NFKC" => Self::Nfkc,
            "NFKD" => Self::Nfkd,
            "Strip" => Self::Strip,
            "Prepend" => Self::Prepend,
            "ByteFallback" => Self::ByteFallback,
            "Fuse" => Self::Fuse,
            "ByteLevelDecoder" => Self::ByteLevelDecoder,
            "TemplateProcessing" => Self::TemplateProcessing,
            "BertProcessing" => Self::BertProcessing,
            "RobertaProcessing" => Self::RobertaProcessing,
            _ => return None,
        })
    }

    /// The name the document writes for this kind.
    pub fn name(&self) -> &str {
        match self {
            Self::Sequence => "Sequence",
            Self::ByteLevel => "ByteLevel",
            Self::Replace => "Replace",
            Self::Metaspace => "Metaspace",
            Self::Whitespace => "Whitespace",
            Self::Split => "Split",
            Self::Digits => "Digits",
            Self::Punctuation => "Punctuation",
            Self::BertPreTokenizer => "BertPreTokenizer",
            Self::Lowercase => "Lowercase",
            Self::Nfc => "NFC",
            Self::Nfd => "NFD",
            Self::Nfkc => "NFKC",
            Self::Nfkd => "NFKD",
            Self::Strip => "Strip",
            Self::Prepend => "Prepend",
            Self::ByteFallback => "ByteFallback",
            Self::Fuse => "Fuse",
            Self::ByteLevelDecoder => "ByteLevelDecoder",
            Self::TemplateProcessing => "TemplateProcessing",
            Self::BertProcessing => "BertProcessing",
            Self::RobertaProcessing => "RobertaProcessing",
            Self::Other(name) => name,
        }
    }

    /// Whether the component holds the stages that follow it.
    pub const fn is_sequence(&self) -> bool {
        matches!(self, Self::Sequence)
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerComponentKind;

    #[test]
    fn the_components_round_trip_through_their_names() {
        for kind in [
            TokenizerComponentKind::Sequence,
            TokenizerComponentKind::ByteLevel,
            TokenizerComponentKind::Replace,
            TokenizerComponentKind::Nfkc,
            TokenizerComponentKind::TemplateProcessing,
            TokenizerComponentKind::ByteLevelDecoder,
        ] {
            assert_eq!(
                TokenizerComponentKind::of_name(kind.name()),
                kind,
                "{kind:?}"
            );
            assert!(TokenizerComponentKind::known(kind.name()).is_some());
        }

        assert!(TokenizerComponentKind::Sequence.is_sequence());
        assert!(!TokenizerComponentKind::ByteLevel.is_sequence());
    }

    #[test]
    fn a_component_the_reader_does_not_know_is_kept_by_name() {
        // The library lets an application register its own component, so the set is closed for the
        // format and open for its users: an unknown name is kept rather than refused.
        let kind = TokenizerComponentKind::of_name("MySplitter");

        assert_eq!(
            kind,
            TokenizerComponentKind::Other("MySplitter".to_string())
        );
        assert_eq!(kind.name(), "MySplitter");
        assert_eq!(TokenizerComponentKind::known("MySplitter"), None);
    }
}
