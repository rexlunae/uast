use std::collections::HashMap;

use uast_core::{Feature, LanguageTag, Morpheme, MorphemeKind, Span, UPos};

use crate::{Catalog, Morphology, Piece, WordUnits};

use super::entry::Entry;

/// General lexicon-guided morphological segmenter for unspaced scripts
/// (such as Chinese, Thai, Lao, Khmer, and Burmese).
///
/// Unicode word segmentation (ICU) frequently joins or splits adjacent
/// unspaced words differently from a language's lexicon (for example, merging
/// Chinese `我` + `不` into `"我不"`). `LexiconMorphology` runs shortest-path
/// dynamic programming over the character lattice of each contiguous run of
/// pieces, minimizing `(unknown_chars, word_count, split_penalty)` against the
/// catalog's entries for the language. Known multi-character words beat
/// fragmented splits, while unknown ICU pieces stay intact as `UPos::X` so the
/// clause reader refuses them honestly by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconMorphology {
    languages: Vec<LanguageTag>,
    entries: Vec<Entry>,
    entry_index: HashMap<String, usize>,
    max_word_chars: usize,
}

impl LexiconMorphology {
    /// Builds a lexicon-guided segmenter for `language` from `catalog`.
    pub fn new(language: LanguageTag, catalog: &Catalog) -> Self {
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
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.form.len()));
        let mut entry_index = HashMap::with_capacity(entries.len());
        for (idx, entry) in entries.iter().enumerate() {
            entry_index.entry(entry.form.clone()).or_insert(idx);
        }
        let max_word_chars = entries
            .iter()
            .map(|entry| entry.form.chars().count())
            .max()
            .unwrap_or(0)
            .max(1);
        Self {
            languages: vec![language],
            entries,
            entry_index,
            max_word_chars,
        }
    }

    fn entry(&self, form: &str) -> Option<&Entry> {
        self.entry_index
            .get(form)
            .and_then(|&idx| self.entries.get(idx))
    }

    fn word_units(&self, form: String, span: Span) -> WordUnits {
        if let Some(entry) = self.entry(&form) {
            let morphemes = vec![Morpheme {
                form: entry.lemma.clone(),
                kind: MorphemeKind::Root,
                segments: std::iter::once(0..form.len()).collect(),
                gloss: Some(entry.upos.to_string()),
            }];
            WordUnits {
                form,
                span,
                morphemes,
                pieces: 1,
            }
        } else {
            WordUnits {
                morphemes: vec![Morpheme {
                    form: form.clone(),
                    kind: MorphemeKind::Root,
                    segments: std::iter::once(0..form.len()).collect(),
                    gloss: Some(UPos::X.to_string()),
                }],
                form,
                span,
                pieces: 1,
            }
        }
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

        let mut piece_end_from: Vec<Option<usize>> = vec![None; m];
        let mut char_cursor = 0usize;
        for piece in run {
            let count = piece.text.chars().count();
            if count > 0 && char_cursor + count <= m {
                piece_end_from[char_cursor] = Some(char_cursor + count);
            }
            char_cursor += count;
        }

        // Cost tuple: (unknown_chars, word_count, split_penalty).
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
                if self.entry(sub).is_some() {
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
            spans.push((char_bytes[start], char_bytes[cursor]));
            cursor = start;
        }
        spans.reverse();

        for (start_byte, end_byte) in spans {
            let form = text[start_byte..end_byte].to_string();
            let span = Span::new(
                base_offset + start_byte as u64,
                base_offset + end_byte as u64,
            )
            .expect("character slice within a contiguous piece run has a valid span");
            out.push(self.word_units(form, span));
        }
    }
}

impl Morphology for LexiconMorphology {
    fn languages(&self) -> &[LanguageTag] {
        &self.languages
    }

    fn word_at(&self, sentence: &[Piece], at: usize) -> Option<WordUnits> {
        let piece = sentence.get(at)?;
        Some(self.word_units(piece.text.clone(), piece.span))
    }

    fn words(&self, sentence: &[Piece]) -> Vec<WordUnits> {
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

    fn lemma(&self, word: &WordUnits) -> String {
        word.morphemes
            .first()
            .map(|first| first.form.clone())
            .unwrap_or_else(|| word.form.clone())
    }

    fn features(&self, word: &WordUnits) -> Vec<Feature> {
        self.entry(&word.form)
            .map(|entry| entry.features.clone())
            .unwrap_or_default()
    }
}
