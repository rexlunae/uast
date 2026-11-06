//! Which of the four pipeline slots a stage was written in.

use serde::{Deserialize, Serialize};

/// The slot of the pipeline a component sits in.
///
/// A tokenizer's pipeline is four named slots, and the *slot* is half the fact: `ByteLevel` as a
/// pre-tokenizer splits text, while `ByteLevel` as a decoder turns tokens back into text — the same
/// component doing opposite jobs. A tree that emitted the stages without saying which slot each
/// came from would describe a pipeline that cannot be read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenizerStageRole {
    /// Text is normalized before it is split.
    Normalize,
    /// Text is split into words.
    PreTokenize,
    /// Special tokens are placed around a sequence.
    PostProcess,
    /// Tokens are turned back into text.
    Decode,
}

impl TokenizerStageRole {
    /// The four slots, in the order a pipeline applies them.
    pub const ALL: [Self; 4] = [
        Self::Normalize,
        Self::PreTokenize,
        Self::PostProcess,
        Self::Decode,
    ];

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Normalize => "normalize",
            Self::PreTokenize => "pre-tokenize",
            Self::PostProcess => "post-process",
            Self::Decode => "decode",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerStageRole;

    #[test]
    fn the_four_slots_are_named_in_the_order_they_apply() {
        let names: Vec<&str> = TokenizerStageRole::ALL
            .iter()
            .map(|role| role.name())
            .collect();

        assert_eq!(
            names,
            vec!["normalize", "pre-tokenize", "post-process", "decode"]
        );
    }
}
