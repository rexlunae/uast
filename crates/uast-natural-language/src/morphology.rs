use uast_core::{
    DependencyAnalysis, Feature, LanguageError, LanguageTag, Lexeme, Morpheme, Span, UPos,
};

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
}

/// A piece of a sentence before it is a word: what the segmenter gave, and
/// where it stood in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub span: Span,
}

/// One word, as a morphological layer read it: the pieces it covers and the
/// morphemes inside them, each naming its part of speech.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordUnits {
    /// The word's form: its pieces run together, である or 山体.
    pub form: String,
    pub span: Span,
    /// How many segmenter pieces the word covers.
    pub pieces: usize,
    /// The word's morphemes, in order. Their segments index `form`.
    pub morphemes: Vec<Morpheme>,
}

impl WordUnits {
    /// Checks that the morphemes cover `form` exactly, in order, so nothing is
    /// invented and nothing is lost: a word is written back from its morphemes
    /// alone.
    pub fn check(&self) -> Result<(), LanguageError> {
        let mut cursor = 0;
        for morpheme in &self.morphemes {
            morpheme.check(&self.form)?;
            let start = morpheme
                .segments
                .first()
                .ok_or_else(|| {
                    LanguageError::new(format!("morpheme {:?} has no text", morpheme.form))
                })?
                .start;
            if start != cursor {
                return Err(LanguageError::new(format!(
                    "morpheme {:?} starts at byte {start}, where byte {cursor} was expected",
                    morpheme.form
                )));
            }
            cursor = morpheme.segments.last().expect("a first segment").end;
        }
        if cursor != self.form.len() {
            return Err(LanguageError::new(format!(
                "the morphemes of {:?} cover {cursor} of its {} bytes",
                self.form,
                self.form.len()
            )));
        }
        Ok(())
    }

    /// What each morpheme is written as, in order.
    pub fn surfaces(&self) -> Vec<&str> {
        self.morphemes
            .iter()
            .filter_map(|morpheme| {
                let segment = morpheme.segments.first()?;
                self.form.get(segment.clone())
            })
            .collect()
    }

    /// The morphemes of one part of speech, in order.
    pub fn of_class(&self, upos: UPos) -> impl Iterator<Item = &Morpheme> {
        self.morphemes
            .iter()
            .filter(move |morpheme| morpheme.gloss.as_deref() == Some(upos.to_string().as_str()))
    }

    /// The last lexical morpheme's part of speech: the one that decides what
    /// the word does in a clause. である ends in a verb, so it is a verb.
    pub fn upos(&self) -> Option<UPos> {
        self.morphemes
            .iter()
            .rev()
            .find_map(|morpheme| morpheme.gloss.as_deref()?.parse().ok())
    }

    /// The lexicon entries a word is made from, when the lexicon lists them.
    pub fn entries<'a>(&self, lexicon: &'a [Lexeme]) -> Vec<&'a Lexeme> {
        self.morphemes
            .iter()
            .filter_map(|morpheme| {
                lexicon
                    .iter()
                    .find(|entry| entry.match_word(&morpheme.form).is_some())
            })
            .collect()
    }
}

/// A sentence after a morphological layer read it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Morphological {
    pub words: Vec<WordUnits>,
}

impl Morphological {
    /// Records each word's morphemes on the analysis's word of the same form,
    /// so an analysis read through this layer carries what it was read from.
    pub fn apply(&self, analysis: &mut DependencyAnalysis) {
        for word in &mut analysis.words {
            if let Some(units) = self.words.iter().find(|units| units.form == word.form) {
                word.morphemes = units.morphemes.clone();
            }
        }
    }
}
