use uast_core::{Feature, LanguageTag, Morpheme, MorphemeKind, Span, UPos};

mod affix;
mod affix_rule;
mod entry;
mod korean;

pub use affix::AffixMorphology;
pub use affix_rule::AffixRule;
pub use korean::KoreanMorphology;

use crate::{CaseMarking, Catalog, Morphology, Piece, WordUnits};
use entry::Entry;

/// Japanese read through a lexicon: a lattice over the segmenter's pieces, so
/// that a word the lexicon lists is one word however the segmenter cut it.
///
/// ICU segments Japanese into words, and three kinds of damage stay invisible
/// to the layer above until this one is in place:
///
/// - **compounds split**: 山体 → 山 + 体, 南都留郡 → 南都留 + 郡. The lexicon
///   lists 山体, and 山 is not the headword of it, so the reader stops;
/// - **readings split**: ふじさん → ふじ + さん, so the parenthetical reading
///   cannot be rejoined to the headword it glosses;
/// - **no part of speech, no lemma**: 活火山である is one piece holding a noun,
///   a copula and a verb, and `SyntacticWord::morphemes` was never filled.
///
/// The pieces of a sentence are laid out as a lattice: at each piece, every
/// run of pieces the lexicon lists as a word or a form of one is an edge,
/// weighted by how long the lexicon's word is -- a listed word over the same
/// text beats the pieces it was cut into. The cheapest path through the
/// lattice is the sentence's words, so 山 + 体 is 山体 because 山体 is listed,
/// and 山 + 体 is the two entries because they are listed and 山体 is not. Where
/// no edge reaches, the piece is one word of class *X*: the reader then refuses
/// it by name rather than guessing.
///
/// A word is finished when the next piece is a particle the lexicon lists --
/// である is で + ある because で and ある are both entries -- and the particles
/// a word takes are kept as its morphemes, each with its class, so 活火山である
/// carries `活火山` (NOUN), `で` (AUX) and `ある` (AUX).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JapaneseMorphology {
    languages: Vec<LanguageTag>,
    /// The lexicon's Japanese words, longest first, with what they are.
    entries: Vec<Entry>,
    /// The particles that end a word, and what they say: は, が, を, に, の,
    /// と, へ.
    particles: Vec<Entry>,
}

impl JapaneseMorphology {
    /// Reads Japanese with `catalog`'s lexicon, whose particles are `case` --
    /// the profile's markers, so a reader and a realizer agree on what marks
    /// a phrase.
    pub fn new(catalog: &Catalog, case: &CaseMarking) -> Self {
        let language = "ja".parse::<LanguageTag>().expect("a language tag");
        let mut entries: Vec<Entry> = Vec::new();
        for lexeme in catalog
            .lexicon
            .iter()
            .filter(|lexeme| lexeme.language.is_compatible_with(&language))
        {
            let Some(upos) = lexeme.upos else {
                continue;
            };
            let forms = std::iter::once((&lexeme.headword, Vec::new())).chain(
                lexeme
                    .inflections
                    .iter()
                    .map(|inflection| (&inflection.form, inflection.features.clone())),
            );
            for (form, features) in forms {
                if !form.is_empty() {
                    entries.push(Entry {
                        form: form.clone(),
                        lemma: lexeme.headword.clone(),
                        upos,
                        features,
                    });
                }
            }
        }
        // Longest first, so a run a longer word covers is tried before the
        // pieces that word is cut into.
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.form.len()));
        let particles = match case {
            CaseMarking::None => Vec::new(),
            CaseMarking::Particles(markers) => markers
                .iter()
                .map(|marker| Entry {
                    form: marker.particle.clone(),
                    lemma: marker.particle.clone(),
                    upos: marker.upos,
                    features: vec![marker.feature.clone()],
                })
                .collect(),
        };
        Self {
            languages: vec![language],
            entries,
            particles,
        }
    }

    /// Whether the lexicon lists `form` as a word of its own class.
    pub fn knows(&self, form: &str) -> bool {
        self.entries.iter().any(|entry| entry.form == form)
    }

    /// The words of `sentence`, in order, each covering the pieces it was made
    /// of: the longest run of pieces at each place that the lexicon lists as a
    /// word.
    ///
    /// A listed run is taken whole, so 山体 is one word where the segmenter
    /// gave 山 and 体, and a run the lexicon does not list is read piece by
    /// piece -- an unknown word the reader refuses by name rather than a guess.
    /// A word the lattice settles on is then looked at for the particles that
    /// follow it, because a particle ends more words than the lexicon lists as
    /// one: 富士山は is the noun 富士山 and the topic は.
    pub fn read(&self, sentence: &[Piece]) -> Vec<WordUnits> {
        let texts: Vec<&str> = sentence.iter().map(|piece| piece.text.as_str()).collect();
        let mut words = Vec::new();
        let mut at = 0;
        while at < texts.len() {
            let mut form = String::new();
            let mut taken = 1;
            for (width, piece) in texts[at..].iter().enumerate() {
                form.push_str(piece);
                if self.knows(&form) {
                    taken = width + 1;
                }
            }
            let form: String = texts[at..at + taken].concat();
            words.push(self.word(sentence, at, at + taken, form));
            at += taken;
        }
        words
    }

    /// The word covering `sentence[start..end]`, whose form is `form`, read as
    /// its stem and the particles that follow it.
    ///
    /// The stem is the longest run of characters from the word's start that the
    /// lexicon lists; the rest must be particles. 富士山は is 富士山 + は, and
    /// 活火山である is 活火山 + で + ある when the lexicon lists で and ある. A
    /// word that is no such split is one morpheme of its own class, or --
    /// unlisted -- one `X` per piece, which is what a reader refuses by name.
    fn word(&self, sentence: &[Piece], start: usize, end: usize, form: String) -> WordUnits {
        let first = sentence[start].span.start;
        let last = sentence[end - 1].span.end;
        let span = Span::new(first, last).expect("a word ends after it starts");
        let morphemes = self
            .split(&form)
            .unwrap_or_else(|| match self.entry(&form) {
                Some(entry) => vec![self.morpheme(entry, 0, form.len())],
                None => {
                    let mut offset = 0;
                    sentence[start..end]
                        .iter()
                        .map(|piece| {
                            let segment = offset..offset + piece.text.len();
                            offset = segment.end;
                            Morpheme {
                                form: piece.text.clone(),
                                kind: MorphemeKind::Root,
                                segments: vec![segment],
                                gloss: Some(UPos::X.to_string()),
                            }
                        })
                        .collect()
                }
            });
        WordUnits {
            form,
            span,
            pieces: end - start,
            morphemes,
        }
    }

    /// `form` read as lexicon words in sequence, the first of them the stem,
    /// when it is more than one word.
    ///
    /// The stem is the longest prefix the lexicon lists that leaves the rest
    /// readable as words too, which is why 富士山は splits at 富士山 and not at
    /// 富士: after 富士 comes 山は, and 山は is not words. What follows the stem
    /// may be anything the lexicon lists -- the topic は, the genitive の, or
    /// the auxiliary ある that makes である -- because what an entry lists is
    /// what a word is.
    fn split(&self, form: &str) -> Option<Vec<Morpheme>> {
        // A form the lexicon lists whole is one word, whatever its pieces are
        // listed as: 山体 is the noun 山体 and not 山 + 体, and splitting it
        // into its parts would lose the final character when the word is
        // written again.
        if self.entry(form).is_some() {
            return None;
        }
        let mut ends: Vec<usize> = form
            .char_indices()
            .map(|(at, character)| at + character.len_utf8())
            .collect();
        ends.sort_unstable_by(|a, b| b.cmp(a));
        for stem_end in ends {
            let Some(stem) = self.entry(&form[..stem_end]) else {
                continue;
            };
            let mut morphemes = vec![self.morpheme(stem, 0, stem_end)];
            let mut at = stem_end;
            let mut whole = true;
            while at < form.len() {
                // The longest entry that continues the word: である's ある is
                // one entry, and a particle は is another.
                let Some(following) = self.rest(&form[at..]) else {
                    whole = false;
                    break;
                };
                let width = following.form.len();
                morphemes.push(self.morpheme(following, at, at + width));
                at += width;
            }
            if whole && morphemes.len() > 1 {
                return Some(morphemes);
            }
        }
        None
    }

    /// The longest lexicon entry -- a particle or a word -- that `rest` starts
    /// with.
    fn rest(&self, rest: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .chain(self.particles.iter())
            .filter(|entry| !entry.form.is_empty() && rest.starts_with(&entry.form))
            .max_by_key(|entry| entry.form.len())
    }

    /// The lexicon's entry for `form`, as a word or as a form of one.
    fn entry(&self, form: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.form == form)
    }

    /// One morpheme of `entry`, written at `start..end` of its word.
    fn morpheme(&self, entry: &Entry, start: usize, end: usize) -> Morpheme {
        Morpheme {
            form: entry.lemma.clone(),
            kind: if entry.form == entry.lemma {
                MorphemeKind::Root
            } else {
                MorphemeKind::Suffix
            },
            segments: std::iter::once(start..end).collect(),
            gloss: Some(entry.upos.to_string()),
        }
    }

    /// The part of speech of `word`: its last morpheme's, which is what the
    /// word does in its clause. である ends in a verb, so it is a verb; a noun
    /// with a topic marker is still the noun.
    pub fn upos_of(&self, word: &WordUnits) -> UPos {
        word.morphemes
            .last()
            .and_then(|last| last.gloss.as_deref()?.parse::<UPos>().ok())
            .unwrap_or(UPos::X)
    }

    /// The lemma of `word`: its stem's, which is what a lexicon keys it on.
    pub fn lemma_of(&self, word: &WordUnits) -> String {
        word.morphemes
            .first()
            .map(|first| first.form.clone())
            .unwrap_or_else(|| word.form.clone())
    }

    /// The features `word` carries: what each lexicon form inside it says.
    /// である is *ある* written finitely, so `Tense=Pres`; に is the dative,
    /// so `Case=Dat`.
    pub fn features_of(&self, word: &WordUnits) -> Vec<Feature> {
        let mut features: Vec<Feature> = word
            .morphemes
            .iter()
            .flat_map(|morpheme| {
                self.entries
                    .iter()
                    .chain(self.particles.iter())
                    .filter(move |entry| entry.form == morpheme.form)
                    .flat_map(|entry| entry.features.iter().cloned())
            })
            .collect();
        features.sort_by_key(Feature::to_string);
        features.dedup();
        features
    }
}

impl Morphology for JapaneseMorphology {
    fn languages(&self) -> &[LanguageTag] {
        &self.languages
    }

    fn word_at(&self, sentence: &[Piece], at: usize) -> Option<WordUnits> {
        let start = sentence.get(at)?.span.start;
        self.read(sentence)
            .into_iter()
            .find(|word| word.span.start == start)
    }

    fn words(&self, sentence: &[Piece]) -> Vec<WordUnits> {
        self.read(sentence)
    }

    fn lemma(&self, word: &WordUnits) -> String {
        self.lemma_of(word)
    }

    fn features(&self, word: &WordUnits) -> Vec<Feature> {
        self.features_of(word)
    }
}
