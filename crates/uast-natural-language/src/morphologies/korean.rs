use std::collections::HashSet;

use uast_core::{Feature, LanguageTag, Morpheme, MorphemeKind, Span, UPos};

use super::entry::Entry;
use super::korean_conjugate::{Deinflected, deinflect as korean_deinflect};
use crate::{CaseMarking, Catalog, Morphology, Piece, WordUnits};

/// Korean morphological splitter for attached postpositional particles (*josa*).
///
/// Korean writes spaces between phrases (*eojeol*), attaching case and topic
/// particles directly to their noun (*아이가*, *책을*). This layer splits a
/// known *josa* off a listed stem while checking Hangul final-consonant
/// (*batchim*) allomorphy (`이`/`은`/`을`/`과` after a closed syllable;
/// `가`/`는`/`를`/`와` after an open syllable), and leaves listed stems like
/// `가방` intact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KoreanMorphology {
    languages: Vec<LanguageTag>,
    entries: Vec<Entry>,
    known_lemmas: HashSet<(String, UPos)>,
    particles: Vec<Entry>,
}

impl KoreanMorphology {
    /// Builds a Korean morphological layer from `catalog` and `case` markers.
    pub fn new(catalog: &Catalog, case: &CaseMarking) -> Self {
        let language = "ko".parse::<LanguageTag>().expect("a language tag");
        let mut entries = Vec::new();
        let mut known_lemmas = HashSet::new();
        for lexeme in catalog
            .lexicon
            .iter()
            .filter(|lexeme| lexeme.language.is_compatible_with(&language))
        {
            let Some(upos) = lexeme.upos else {
                continue;
            };
            known_lemmas.insert((lexeme.headword.clone(), upos));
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
        let mut particles: Vec<Entry> = match case {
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
        // Longest particle first so multi-syllable particles (`에서`, `으로`)
        // match before single-syllable suffixes (`에`, `로`).
        particles.sort_by_key(|entry| std::cmp::Reverse(entry.form.len()));
        Self {
            languages: vec![language],
            entries,
            known_lemmas,
            particles,
        }
    }

    fn deinflect_known_all(&self, form: &str) -> Vec<Deinflected> {
        let mut matches = Vec::new();
        let mut seen: HashSet<(String, UPos, Vec<String>)> = HashSet::new();
        for candidate in korean_deinflect(form) {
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
        matches
    }

    fn deinflect_known(&self, form: &str) -> Option<Deinflected> {
        let mut matches = self.deinflect_known_all(form);
        if matches.len() == 1 {
            matches.pop()
        } else {
            None
        }
    }

    fn find_entry(&self, form: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.form == form)
    }

    fn find_particle(&self, form: &str) -> Option<&Entry> {
        self.particles.iter().find(|entry| entry.form == form)
    }

    fn split_josa(&self, piece: &Piece) -> Option<(WordUnits, WordUnits)> {
        // Never split a token that is already a listed lexicon word or particle.
        if self.find_entry(&piece.text).is_some() || self.find_particle(&piece.text).is_some() {
            return None;
        }
        for particle in &self.particles {
            let Some(stem) = piece.text.strip_suffix(particle.form.as_str()) else {
                continue;
            };
            if stem.is_empty() || !batchim_compatible(stem, &particle.form) {
                continue;
            }
            let Some(stem_entry) = self.find_entry(stem) else {
                continue;
            };
            if !matches!(stem_entry.upos, UPos::Noun | UPos::Propn | UPos::Pron) {
                continue;
            }
            let split = piece.span.start + stem.len() as u64;
            let stem_span = Span::new(piece.span.start, split)?;
            let particle_span = Span::new(split, piece.span.end)?;
            let stem_unit = WordUnits {
                form: stem.to_string(),
                span: stem_span,
                pieces: 1,
                morphemes: vec![Morpheme {
                    form: stem_entry.lemma.clone(),
                    kind: MorphemeKind::Root,
                    segments: std::iter::once(0..stem.len()).collect(),
                    gloss: Some(stem_entry.upos.to_string()),
                }],
            };
            let particle_unit = WordUnits {
                form: particle.form.clone(),
                span: particle_span,
                pieces: 0,
                morphemes: vec![Morpheme {
                    form: particle.lemma.clone(),
                    kind: MorphemeKind::Suffix,
                    segments: std::iter::once(0..particle.form.len()).collect(),
                    gloss: Some(particle.upos.to_string()),
                }],
            };
            return Some((stem_unit, particle_unit));
        }
        None
    }
}

impl Morphology for KoreanMorphology {
    fn languages(&self) -> &[LanguageTag] {
        &self.languages
    }

    fn word_at(&self, sentence: &[Piece], at: usize) -> Option<WordUnits> {
        let piece = sentence.get(at)?;
        if let Some(entry) = self.find_entry(&piece.text) {
            return Some(WordUnits {
                form: piece.text.clone(),
                span: piece.span,
                pieces: 1,
                morphemes: vec![Morpheme {
                    form: entry.lemma.clone(),
                    kind: MorphemeKind::Root,
                    segments: std::iter::once(0..piece.text.len()).collect(),
                    gloss: Some(entry.upos.to_string()),
                }],
            });
        }
        if let Some(particle) = self.find_particle(&piece.text) {
            return Some(WordUnits {
                form: piece.text.clone(),
                span: piece.span,
                pieces: 1,
                morphemes: vec![Morpheme {
                    form: particle.lemma.clone(),
                    kind: MorphemeKind::Suffix,
                    segments: std::iter::once(0..piece.text.len()).collect(),
                    gloss: Some(particle.upos.to_string()),
                }],
            });
        }
        if let Some(deinflected) = self.deinflect_known(&piece.text) {
            return Some(WordUnits {
                form: piece.text.clone(),
                span: piece.span,
                pieces: 1,
                morphemes: vec![Morpheme {
                    form: deinflected.lemma,
                    kind: MorphemeKind::Root,
                    segments: std::iter::once(0..piece.text.len()).collect(),
                    gloss: Some(deinflected.upos.to_string()),
                }],
            });
        }
        None
    }

    fn words(&self, sentence: &[Piece]) -> Vec<WordUnits> {
        let mut out = Vec::with_capacity(sentence.len());
        for (at, piece) in sentence.iter().enumerate() {
            if let Some((stem, particle)) = self.split_josa(piece) {
                out.push(stem);
                out.push(particle);
            } else if let Some(word) = self.word_at(sentence, at) {
                out.push(word);
            } else {
                out.push(WordUnits {
                    form: piece.text.clone(),
                    span: piece.span,
                    pieces: 1,
                    morphemes: Vec::new(),
                });
            }
        }
        out
    }

    fn features(&self, word: &WordUnits) -> Vec<Feature> {
        if let Some(entry) = self.find_entry(&word.form) {
            let mut features = entry.features.clone();
            if entry.upos == UPos::Adj
                && entry.form == entry.lemma
                && entry.lemma.ends_with('다')
                && !features
                    .iter()
                    .any(|f| f.name == uast_core::FeatureName::TENSE)
            {
                features.push("Tense=Pres".parse().expect("Tense=Pres"));
            }
            return features;
        }
        if let Some(particle) = self.find_particle(&word.form) {
            return particle.features.clone();
        }
        if let Some(deinflected) = self.deinflect_known(&word.form) {
            return deinflected.features;
        }
        Vec::new()
    }

    fn ambiguity(&self, word: &WordUnits) -> Option<String> {
        if self.find_entry(&word.form).is_some() || self.find_particle(&word.form).is_some() {
            return None;
        }
        let matches = self.deinflect_known_all(&word.form);
        if matches.len() > 1 {
            let readings: Vec<String> = matches
                .iter()
                .map(|m| format!("{} ({})", m.lemma, m.upos))
                .collect();
            return Some(format!(
                "{:?} has multiple Korean morphological readings ({}), so it cannot be disambiguated",
                word.form,
                readings.join(", ")
            ));
        }
        None
    }
}

/// Checks Hangul syllable-final consonant (*batchim*) compatibility for
/// allomorphic Korean particles. Non-Hangul stems pass through unchecked.
fn batchim_compatible(stem: &str, particle: &str) -> bool {
    let Some(last) = stem.chars().last() else {
        return false;
    };
    let code = last as u32;
    if !(0xAC00..=0xD7A3).contains(&code) {
        return true;
    }
    let has_batchim = !(code - 0xAC00).is_multiple_of(28);
    match particle {
        "이" | "은" | "을" | "과" | "으로" => has_batchim,
        "가" | "는" | "를" | "와" => !has_batchim,
        _ => true,
    }
}
