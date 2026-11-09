use serde::{Deserialize, Serialize};

/// How a morpheme attaches to the word it is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MorphemeKind {
    /// The lexical core, which may be discontinuous, as Arabic *k-t-b*.
    Root,
    Prefix,
    Suffix,
    /// Inserted inside the root, as Tagalog *-um-* in *sumulat*.
    Infix,
    /// Two parts around the stem, as German *ge-…-t* in *gesagt*.
    Circumfix,
    /// A bound word, as French *l'* or Latin *-que*.
    Clitic,
    /// A vowel pattern interleaved with a root, as Arabic *-a-i-* in *kātib*.
    Transfix,
    /// A copy of part of the stem, as Indonesian *orang-orang*.
    Reduplicant,
}

impl MorphemeKind {
    /// Whether the morpheme may occupy more than one stretch of the word.
    pub fn may_be_discontinuous(self) -> bool {
        matches!(self, Self::Root | Self::Circumfix | Self::Transfix)
    }
}
