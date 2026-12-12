use std::collections::{HashMap, HashSet};

use uast_core::{ConceptId, Feature, LanguageTag, Morpheme, MorphemeKind, Span, UPos};

mod affix;
mod affix_rule;
mod entry;
mod japanese_conjugate;
mod korean;
mod korean_conjugate;
mod lexicon;

pub use affix::AffixMorphology;
pub use affix_rule::AffixRule;
pub(crate) use japanese_conjugate::inflect as japanese_inflect;
pub use korean::KoreanMorphology;
pub(crate) use korean_conjugate::inflect as korean_inflect;
pub use lexicon::LexiconMorphology;

use crate::{CaseMarking, Catalog, Morphology, Piece, WordUnits};
use entry::Entry;
use japanese_conjugate::{Deinflected, deinflect as japanese_deinflect};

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
    /// O(1) lookup from surface form to its first index in `entries`.
    entry_index: HashMap<String, usize>,
    /// Known `(lemma, UPos)` pairs from the catalog for O(1) reverse
    /// de-inflection verification of conjugated verbs and adjectives.
    known_lemmas: HashSet<(String, UPos)>,
    /// Sorted unique concept IDs attached to each `(lemma, UPos)` in the
    /// catalog, used to recognize orthographic variants of the same sense
    /// (such as `いい` and `よい`) without falsely flagging ambiguity.
    lemma_concepts: HashMap<(String, UPos), Vec<ConceptId>>,
    /// The particles that end a word, and what they say: は, が, を, に, の,
    /// と, へ.
    particles: Vec<Entry>,
    /// O(1) lookup from particle surface form to its index in `particles`.
    particle_index: HashMap<String, usize>,
    /// Maximum character length considered for a single lattice edge.
    max_word_chars: usize,
}

impl JapaneseMorphology {
    /// Reads Japanese with `catalog`'s lexicon, whose particles are `case` --
    /// the profile's markers, so a reader and a realizer agree on what marks
    /// a phrase.
    pub fn new(catalog: &Catalog, case: &CaseMarking) -> Self {
        let language = "ja".parse::<LanguageTag>().expect("a language tag");
        let mut entries: Vec<Entry> = Vec::new();
        let mut known_lemmas: HashSet<(String, UPos)> = HashSet::new();
        let mut lemma_concepts: HashMap<(String, UPos), Vec<ConceptId>> = HashMap::new();
        for lexeme in catalog
            .lexicon
            .iter()
            .filter(|lexeme| lexeme.language.is_compatible_with(&language))
        {
            let Some(upos) = lexeme.upos else {
                continue;
            };
            known_lemmas.insert((lexeme.headword.clone(), upos));
            if !lexeme.concepts.is_empty() {
                let slot = lemma_concepts
                    .entry((lexeme.headword.clone(), upos))
                    .or_default();
                for concept in &lexeme.concepts {
                    if !slot.contains(concept) {
                        slot.push(concept.clone());
                    }
                }
                slot.sort();
            }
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
        let mut entry_index = HashMap::with_capacity(entries.len());
        for (idx, entry) in entries.iter().enumerate() {
            entry_index.entry(entry.form.clone()).or_insert(idx);
        }
        let particles: Vec<Entry> = match case {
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
        let mut particle_index = HashMap::with_capacity(particles.len());
        for (idx, particle) in particles.iter().enumerate() {
            particle_index.entry(particle.form.clone()).or_insert(idx);
        }
        let max_word_chars = entries
            .iter()
            .chain(particles.iter())
            .map(|entry| entry.form.chars().count())
            .max()
            .unwrap_or(0)
            .max(16);
        Self {
            languages: vec![language],
            entries,
            entry_index,
            known_lemmas,
            lemma_concepts,
            particles,
            particle_index,
            max_word_chars,
        }
    }

    /// Whether the lexicon lists `form` directly, marks it as a particle, or
    /// recognizes it as a deterministically conjugated form of a listed
    /// Japanese verb or adjective.
    pub fn knows(&self, form: &str) -> bool {
        self.entry(form).is_some()
            || self.particle(form).is_some()
            || self.has_known_deinflection(form)
    }

    fn particle(&self, form: &str) -> Option<&Entry> {
        self.particle_index
            .get(form)
            .and_then(|&idx| self.particles.get(idx))
    }

    /// All verified reverse de-inflection readings of `form` whose lemma and
    /// `UPos` exist in the catalog, deduplicated by `(lemma, upos, features)`.
    fn deinflect_known_all(&self, form: &str) -> Vec<Deinflected> {
        let mut matches = Vec::new();
        let mut seen: HashSet<(String, UPos, Vec<String>)> = HashSet::new();
        for candidate in japanese_deinflect(form) {
            if !self
                .known_lemmas
                .contains(&(candidate.lemma.clone(), candidate.upos))
            {
                continue;
            }
            let mut feat_keys: Vec<String> =
                candidate.features.iter().map(Feature::to_string).collect();
            feat_keys.sort();
            feat_keys.dedup();
            if seen.insert((candidate.lemma.clone(), candidate.upos, feat_keys)) {
                matches.push(candidate);
            }
        }
        // Canonicalize orthographic variants of the exact same catalog sense
        // and grammatical features (such as `いい` and `よい` both bound to the
        // same ConceptId for `よかった`), while keeping distinct grammatical
        // readings (`Mood=Pot` vs `Voice=Pass`) or distinct senses separate.
        if matches.len() > 1 {
            let first_upos = matches[0].upos;
            let mut first_feats: Vec<String> =
                matches[0].features.iter().map(Feature::to_string).collect();
            first_feats.sort();
            first_feats.dedup();
            let first_concepts = self
                .lemma_concepts
                .get(&(matches[0].lemma.clone(), first_upos))
                .filter(|concepts| !concepts.is_empty());
            if let Some(first_concepts) = first_concepts
                && matches[1..].iter().all(|other| {
                    if other.upos != first_upos {
                        return false;
                    }
                    let mut other_feats: Vec<String> =
                        other.features.iter().map(Feature::to_string).collect();
                    other_feats.sort();
                    other_feats.dedup();
                    other_feats == first_feats
                        && self
                            .lemma_concepts
                            .get(&(other.lemma.clone(), other.upos))
                            .is_some_and(|concepts| concepts == first_concepts)
                })
            {
                matches.truncate(1);
            }
        }
        matches
    }

    /// Reverse-deinflects `form` against the catalog's known Japanese lemmas
    /// when it yields an unambiguous reading.
    fn deinflect_known(&self, form: &str) -> Option<Deinflected> {
        let mut matches = self.deinflect_known_all(form);
        if matches.len() == 1 {
            matches.pop()
        } else {
            None
        }
    }

    /// Whether `form` has at least one known de-inflection (even if ambiguous,
    /// so the DP lattice keeps the word intact and lets analysis report the
    /// ambiguity honestly rather than shattering it into unknown characters).
    fn has_known_deinflection(&self, form: &str) -> bool {
        !self.deinflect_known_all(form).is_empty()
    }

    /// The words of `sentence`, in order, chosen by shortest-path dynamic
    /// programming over the character lattice of each contiguous run of pieces:
    ///
    /// - A listed word or conjugated verb/adjective spanning multiple ICU
    ///   pieces (`山` + `体` -> `山体`, `読ま` + `なかっ` + `た` -> `読まなかった`,
    ///   `大きく` + `ない` -> `大きくない`) is joined into one word.
    /// - A hiragana run that ICU glued together across a word + particle
    ///   boundary (`言` + `えないよ` -> `言えない` + `よ`, `静` + `かに` ->
    ///   `静か` + `に`) is split cleanly at the lexical/morphological boundary.
    /// - Minimizes unknown characters first, then word count, so known words
    ///   and inflected forms beat fragmented or unknown splits while unknown
    ///   ICU pieces stay whole as `X` to be refused cleanly by the reader.
    pub fn read(&self, sentence: &[Piece]) -> Vec<WordUnits> {
        if sentence.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut run_start = 0;
        while run_start < sentence.len() {
            let mut run_end = run_start + 1;
            while run_end < sentence.len()
                && sentence[run_end - 1].span.end == sentence[run_end].span.start
            {
                run_end += 1;
            }
            self.read_contiguous_run(&sentence[run_start..run_end], &mut out);
            run_start = run_end;
        }
        out
    }

    fn read_contiguous_run(&self, run: &[Piece], out: &mut Vec<WordUnits>) {
        let base_offset = run[0].span.start;
        let text: String = run.iter().map(|piece| piece.text.as_str()).collect();
        let mut char_bytes: Vec<usize> = text.char_indices().map(|(byte, _)| byte).collect();
        char_bytes.push(text.len());
        let m = char_bytes.len() - 1;
        if m == 0 {
            return;
        }

        // Map each original ICU piece to its (start_char, end_char) range so
        // unknown spans preserve the segmenter's original word boundaries.
        let mut piece_end_from: Vec<Option<usize>> = vec![None; m];
        let mut char_cursor = 0usize;
        for piece in run {
            let count = piece.text.chars().count();
            if count > 0 && char_cursor + count <= m {
                piece_end_from[char_cursor] = Some(char_cursor + count);
            }
            char_cursor += count;
        }

        // Cost tuple: (unknown_chars, word_count, penalty).
        let inf = (usize::MAX, usize::MAX, usize::MAX);
        let mut best: Vec<(usize, usize, usize)> = vec![inf; m + 1];
        let mut prev: Vec<usize> = vec![0; m + 1];
        best[0] = (0, 0, 0);

        for start in 0..m {
            let base = best[start];
            if base == inf {
                continue;
            }
            let max_end = (start + self.max_word_chars).min(m);
            for end in (start + 1)..=max_end {
                let sub = &text[char_bytes[start]..char_bytes[end]];
                if self.knows(sub) {
                    let candidate = (base.0, base.1.saturating_add(1), base.2);
                    if candidate < best[end] {
                        best[end] = candidate;
                        prev[end] = start;
                    }
                }
            }
            // Fallback 1: keep an untouched unknown ICU piece whole.
            if let Some(piece_end) = piece_end_from[start] {
                let unknown = piece_end - start;
                let candidate = (
                    base.0.saturating_add(unknown),
                    base.1.saturating_add(1),
                    base.2,
                );
                if candidate < best[piece_end] {
                    best[piece_end] = candidate;
                    prev[piece_end] = start;
                }
            }
            // Fallback 2: single-character unknown advance, only used when an
            // ICU piece mixes a known word with unknown characters.
            let candidate = (
                base.0.saturating_add(1),
                base.1.saturating_add(1),
                base.2.saturating_add(1),
            );
            if candidate < best[start + 1] {
                best[start + 1] = candidate;
                prev[start + 1] = start;
            }
        }

        let mut spans = Vec::new();
        let mut cursor = m;
        while cursor > 0 {
            let start = prev[cursor];
            spans.push((start, cursor));
            cursor = start;
        }
        spans.reverse();

        for (start, end) in spans {
            let byte_start = char_bytes[start];
            let byte_end = char_bytes[end];
            let span = Span::new(
                base_offset + byte_start as u64,
                base_offset + byte_end as u64,
            )
            .expect("a word ends after it starts");
            let pieces = run
                .iter()
                .filter(|piece| piece.span.start >= span.start && piece.span.start < span.end)
                .count();
            let form = text[byte_start..byte_end].to_string();
            out.push(self.word_for_span(span, pieces, form));
        }
    }

    /// The word covering `span`, whose form is `form`, read as its stem and
    /// any particles or inflectional suffixes that follow it.
    fn word_for_span(&self, span: Span, pieces: usize, form: String) -> WordUnits {
        let morphemes = if let Some(entry) = self.entry(&form) {
            vec![self.morpheme(entry, 0, form.len())]
        } else if let Some(particle) = self.particle(&form) {
            vec![self.morpheme(particle, 0, form.len())]
        } else if let Some(deinflected) = self.deinflect_known(&form) {
            self.deinflected_morphemes(&form, &deinflected)
        } else if let Some(parts) = self.split(&form) {
            parts
        } else {
            vec![Morpheme {
                form: form.clone(),
                kind: MorphemeKind::Root,
                segments: std::iter::once(0..form.len()).collect(),
                gloss: Some(UPos::X.to_string()),
            }]
        };
        WordUnits {
            form,
            span,
            pieces,
            morphemes,
        }
    }

    fn deinflected_morphemes(&self, form: &str, deinflected: &Deinflected) -> Vec<Morpheme> {
        let gloss = Some(deinflected.upos.to_string());
        if deinflected.stem_bytes > 0
            && deinflected.stem_bytes < form.len()
            && form.is_char_boundary(deinflected.stem_bytes)
        {
            vec![
                Morpheme {
                    form: deinflected.lemma.clone(),
                    kind: MorphemeKind::Root,
                    segments: std::iter::once(0..deinflected.stem_bytes).collect(),
                    gloss: gloss.clone(),
                },
                Morpheme {
                    form: form[deinflected.stem_bytes..].to_string(),
                    kind: MorphemeKind::Suffix,
                    segments: std::iter::once(deinflected.stem_bytes..form.len()).collect(),
                    gloss,
                },
            ]
        } else {
            vec![Morpheme {
                form: deinflected.lemma.clone(),
                kind: MorphemeKind::Root,
                segments: std::iter::once(0..form.len()).collect(),
                gloss,
            }]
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
        self.entry_index
            .get(form)
            .and_then(|&idx| self.entries.get(idx))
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
        if let Some(entry) = self.entry(&word.form) {
            let mut features = entry.features.clone();
            // A Japanese verb's dictionary citation form (`走る`, `見る`, `読む`,
            // including bare lemmas imported from OMW or concept TSVs without
            // an explicit inflection table) is finite plain non-past (`Tense=Pres`).
            if entry.upos == UPos::Verb
                && entry.form == entry.lemma
                && !features.iter().any(|f| {
                    f.name == uast_core::FeatureName::TENSE
                        || f.name == uast_core::FeatureName::VERB_FORM
                })
                && japanese_inflect(&entry.lemma, UPos::Verb, &[]).as_deref()
                    == Some(entry.form.as_str())
            {
                features.push("Tense=Pres".parse().expect("Tense=Pres"));
            }
            features.sort_by_key(Feature::to_string);
            features.dedup();
            return features;
        }
        if self.particle(&word.form).is_none()
            && let Some(deinflected) = self.deinflect_known(&word.form)
        {
            let mut features = deinflected.features;
            features.sort_by_key(Feature::to_string);
            features.dedup();
            return features;
        }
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

    fn ambiguity(&self, word: &WordUnits) -> Option<String> {
        if self.entry(&word.form).is_some() || self.particle(&word.form).is_some() {
            return None;
        }
        let candidates = self.deinflect_known_all(&word.form);
        if candidates.len() <= 1 {
            return None;
        }
        let readings: Vec<String> = candidates
            .iter()
            .map(|c| {
                let mut feats: Vec<String> = c.features.iter().map(Feature::to_string).collect();
                feats.sort();
                feats.dedup();
                format!("{} ({}, {})", c.lemma, c.upos, feats.join("|"))
            })
            .collect();
        Some(format!(
            "{:?} is morphologically ambiguous between {}",
            word.form,
            readings.join(" and ")
        ))
    }
}
