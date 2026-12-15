use super::{Piece, WordUnits};
use uast_core::{Feature, LanguageTag};

/// What a segmenter's pieces are turned into before a clause can be read: the
/// words of the sentence, each with the morphemes it is made of, its lemma and
/// its part of speech.
///
/// ICU splits Japanese into words, and the pipeline stopped there. But a
/// segmenter's piece is not a word in the sense the rest of this crate needs:
/// 活火山である is one piece holding a noun, a copula and a verb, and 山体 is one
/// noun the segmenter splits. Every language written without spaces and every
/// agglutinative language needs this step between segmenting and reading, and
/// which step a language takes is its own: a language a layer does not name is
/// read piece by piece, as every spaced language is.
///
/// The step answers two questions, and they are different ones:
///
/// - **what is one word**: the pieces that make it, and the form they make --
///   山 and 体 are the noun 山体;
/// - **what is a word made of**: its morphemes, each with a part of speech --
///   the noun 活火山, the copula's stem で and the verb ある.
#[allow(clippy::len_without_is_empty)]
pub trait Morphology: std::fmt::Debug {
    /// The languages this layer segments.
    fn languages(&self) -> &[LanguageTag];

    /// Whether `language` is read by this layer.
    fn segments(&self, language: &LanguageTag) -> bool {
        self.languages()
            .iter()
            .any(|tag| tag.is_compatible_with(language))
    }

    /// The word that starts at `at` in `sentence`, or `None` when the pieces
    /// there are not a word this layer knows. The word it returns covers at
    /// least one piece, and its form is those pieces run together.
    fn word_at(&self, sentence: &[Piece], at: usize) -> Option<WordUnits>;

    /// The sentence's words, in order, each read by
    /// [`word_at`](Self::word_at) from the first piece it covers.
    ///
    /// A layer whose words overlap in the lattice overrides this rather than
    /// reading piece by piece: which pieces belong to one word is a question
    /// only the whole sentence can answer.
    fn words(&self, sentence: &[Piece]) -> Vec<WordUnits> {
        let mut words = Vec::new();
        let mut at = 0;
        while at < sentence.len() {
            let word = self.word_at(sentence, at).unwrap_or_else(|| {
                let piece = &sentence[at];
                WordUnits {
                    form: piece.text.clone(),
                    span: piece.span,
                    pieces: 1,
                    morphemes: Vec::new(),
                }
            });
            at += word.pieces.max(1);
            words.push(word);
        }
        words
    }

    /// The lemma of `word`: what a lexicon keys it on. A word's surface is
    /// rarely its citation form in a language that inflects -- ある is *有る* --
    /// so a lexicon that listed surfaces would not know the word.
    fn lemma(&self, word: &WordUnits) -> String {
        word.morphemes
            .first()
            .map(|morpheme| morpheme.form.clone())
            .unwrap_or_else(|| word.form.clone())
    }

    /// The features the morphemes of `word` give it: である is finite and
    /// present, so `Tense=Pres`.
    fn features(&self, word: &WordUnits) -> Vec<Feature>;

    /// When a morphological layer detects competing analyses that differ in
    /// meaning (such as Japanese Ichidan `食べられる`, which is both potential
    /// and passive) and cannot resolve them locally, returns a human-readable
    /// explanation so the reader refuses rather than silently discarding a
    /// reading.
    fn ambiguity(&self, _word: &WordUnits) -> Option<String> {
        None
    }
}
