use uast_core::{LanguageError, Lexeme, Morpheme, Span, UPos};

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
