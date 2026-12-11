use super::{DependencyRelation, Feature, Morpheme, UPos};
use crate::{ConceptId, Span};
use serde::{Deserialize, Serialize};

/// A syntactic word in the Universal Dependencies sense: the unit that takes a
/// part of speech, features and a head.
///
/// It is usually one token, but not always: Spanish *dámelo* is one token and
/// three words (*da me lo*), and German *zum* is *zu dem*. Such words belong
/// to a [`MultiwordToken`](super::MultiwordToken), which holds the span, and
/// their own `span` is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntacticWord {
    pub form: String,
    pub lemma: Option<String>,
    pub upos: UPos,
    /// The treebank's own tag, whose inventory differs per treebank.
    pub xpos: Option<String>,
    pub features: Vec<Feature>,
    /// The index of the head word in the sentence, or `None` for the root.
    pub head: Option<usize>,
    pub relation: DependencyRelation,
    /// The word's text in the source, once aligned, when it is a whole token.
    pub span: Option<Span>,
    /// The CoNLL-U MISC column, kept verbatim.
    pub misc: Option<String>,
    /// The language-neutral semantic concept this word expresses, when source
    /// analysis or a caller resolved one unambiguously.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concept: Option<ConceptId>,
    /// The word's morphemes, when segmented. Their segments index `form`.
    #[serde(default)]
    pub morphemes: Vec<Morpheme>,
}
