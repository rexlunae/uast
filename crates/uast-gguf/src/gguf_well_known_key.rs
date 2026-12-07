/// A metadata key the format gives a meaning to.
///
/// The metadata map is open: a container may hold any key. These are the ones
/// this crate interprets, so the spelling of each lives here once and the
/// lookup by `&str` stays available for every other key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GgufWellKnownKey {
    /// `general.alignment`: the alignment of the tensor data.
    Alignment,
    /// `general.architecture`: the model architecture.
    Architecture,
    /// `general.file_type`: the quantization the container declares.
    FileType,
    /// `tokenizer.ggml.token_type`: the type of each vocabulary entry.
    TokenType,
    /// `split.no`: which part of a split checkpoint this file is.
    SplitNumber,
    /// `split.count`: how many parts the checkpoint has.
    SplitCount,
    /// `split.tensors.count`: how many tensors the whole checkpoint holds.
    SplitTensorsCount,
}

impl GgufWellKnownKey {
    /// The key as the container spells it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Alignment => "general.alignment",
            Self::Architecture => "general.architecture",
            Self::FileType => "general.file_type",
            Self::TokenType => "tokenizer.ggml.token_type",
            Self::SplitNumber => "split.no",
            Self::SplitCount => "split.count",
            Self::SplitTensorsCount => "split.tensors.count",
        }
    }

    /// The well-known key a container's key spells, if it is one.
    pub fn from_key(key: &str) -> Option<Self> {
        [
            Self::Alignment,
            Self::Architecture,
            Self::FileType,
            Self::TokenType,
            Self::SplitNumber,
            Self::SplitCount,
            Self::SplitTensorsCount,
        ]
        .into_iter()
        .find(|known| known.key() == key)
    }
}

impl std::fmt::Display for GgufWellKnownKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.key())
    }
}
