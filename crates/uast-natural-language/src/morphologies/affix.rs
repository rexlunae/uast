use uast_core::{Feature, LanguageTag, Morpheme, MorphemeKind, SuffixRule};

use super::affix_rule::AffixRule;
use crate::{Catalog, LanguageProfile, Morphology, Piece, WordUnits};

type AnalyzedForm = (String, Option<uast_core::UPos>, Vec<Morpheme>, Vec<Feature>);

/// General data-driven affix morphological analyzer for any language.
///
/// Given a [`Catalog`], productive [`SuffixRule`]s (from a
/// [`LanguageProfile`]), and optional prefix [`AffixRule`]s (such as Arabic
/// definite `ال-` or Swahili prefixes), this layer analyzes inflected surface
/// forms back to their lexicon headwords, recording segmented `Morpheme`s and
/// recovered grammatical `Feature`s without hardcoding language-specific code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffixMorphology {
    languages: Vec<LanguageTag>,
    catalog: Catalog,
    prefixes: Vec<AffixRule>,
    suffixes: Vec<SuffixRule>,
}

impl AffixMorphology {
    /// Creates an affix analyzer for `language` from `catalog` and `profile`'s
    /// productive suffix rules.
    pub fn from_profile(
        language: LanguageTag,
        catalog: &Catalog,
        profile: &LanguageProfile,
    ) -> Self {
        Self {
            languages: vec![language],
            catalog: catalog.clone(),
            prefixes: Vec::new(),
            suffixes: profile.suffixes.clone(),
        }
    }

    /// Adds a productive prefix rule to this analyzer.
    pub fn with_prefix(mut self, rule: AffixRule) -> Self {
        self.prefixes.push(rule);
        self
    }

    /// Adds a productive suffix rule to this analyzer.
    pub fn with_suffix(mut self, rule: SuffixRule) -> Self {
        self.suffixes.push(rule);
        self
    }

    fn language(&self) -> &LanguageTag {
        &self.languages[0]
    }

    fn find_exact(&self, form: &str) -> Option<(String, Option<uast_core::UPos>, Vec<Feature>)> {
        let language = self.language();
        self.catalog
            .lexicon
            .iter()
            .filter(|entry| entry.language.is_compatible_with(language))
            .find_map(|entry| {
                entry
                    .match_word(form)
                    .map(|matched| (matched.headword, entry.upos, matched.features))
            })
    }

    fn analyze_form(&self, form: &str) -> Option<AnalyzedForm> {
        // 1. Direct lexicon hit always wins over affix stripping. Leave
        // affix-derived features empty so downstream agreement resolution sees
        // every syncretic reading of the surface form in the lexicon (for
        // example, English *the* or German *das*).
        if let Some((headword, upos, _)) = self.find_exact(form) {
            let morphemes = vec![Morpheme {
                form: headword.clone(),
                kind: MorphemeKind::Root,
                segments: std::iter::once(0..form.len()).collect(),
                gloss: upos.map(|tag| tag.to_string()),
            }];
            return Some((headword, upos, morphemes, Vec::new()));
        }

        // 2. Productive prefix rules (longest prefix first).
        let mut prefixes: Vec<&AffixRule> = self.prefixes.iter().collect();
        prefixes.sort_by_key(|rule| std::cmp::Reverse(rule.prefix.len()));
        for rule in prefixes {
            let Some(stem) = form.strip_prefix(rule.prefix.as_str()) else {
                continue;
            };
            if stem.is_empty() {
                continue;
            }
            if let Some((headword, upos, _)) = self.find_exact(stem)
                && rule.applies_to(upos)
            {
                let split = rule.prefix.len();
                // Emit morphemes in strict surface order (`Prefix` then `Root`)
                // so `WordUnits::check` accepts isolated prefixed words.
                let morphemes = vec![
                    Morpheme {
                        form: rule.prefix.clone(),
                        kind: MorphemeKind::Prefix,
                        segments: std::iter::once(0..split).collect(),
                        gloss: None,
                    },
                    Morpheme {
                        form: headword.clone(),
                        kind: MorphemeKind::Root,
                        segments: std::iter::once(split..form.len()).collect(),
                        gloss: upos.map(|tag| tag.to_string()),
                    },
                ];
                return Some((headword, upos, morphemes, rule.features.clone()));
            }
        }

        // 3. Reverse productive suffix rules (check round-trip `rule.form`).
        let lower = form.to_lowercase();
        for rule in &self.suffixes {
            let Some(stem_base) = lower.strip_suffix(rule.add.as_str()) else {
                continue;
            };
            if stem_base.is_empty() {
                continue;
            }
            let candidates: Vec<String> = if rule.replace && !rule.endings.is_empty() {
                rule.endings
                    .iter()
                    .map(|ending| format!("{stem_base}{ending}"))
                    .collect()
            } else {
                vec![stem_base.to_string()]
            };
            for candidate in candidates {
                let Some((headword, upos, _)) = self.find_exact(&candidate) else {
                    continue;
                };
                if !rule.inflects(upos) {
                    continue;
                }
                // Confirm the forward suffix rule reproduces the exact surface form.
                if rule.applies(&headword, &rule.features)
                    && rule.form(&headword).eq_ignore_ascii_case(&lower)
                {
                    let suffix_start = form.len().saturating_sub(rule.add.len());
                    let suffix_start = if form.is_char_boundary(suffix_start) {
                        suffix_start
                    } else {
                        0
                    };
                    let morphemes = vec![
                        Morpheme {
                            form: headword.clone(),
                            kind: MorphemeKind::Root,
                            segments: std::iter::once(0..suffix_start).collect(),
                            gloss: upos.map(|tag| tag.to_string()),
                        },
                        Morpheme {
                            form: rule.add.clone(),
                            kind: MorphemeKind::Suffix,
                            segments: std::iter::once(suffix_start..form.len()).collect(),
                            gloss: None,
                        },
                    ];
                    return Some((headword, upos, morphemes, rule.features.clone()));
                }
            }
        }

        None
    }
}

impl Morphology for AffixMorphology {
    fn languages(&self) -> &[LanguageTag] {
        &self.languages
    }

    fn word_at(&self, sentence: &[Piece], at: usize) -> Option<WordUnits> {
        let piece = sentence.get(at)?;
        let (_, _, morphemes, _) = self.analyze_form(&piece.text)?;
        Some(WordUnits {
            form: piece.text.clone(),
            span: piece.span,
            pieces: 1,
            morphemes,
        })
    }

    fn lemma(&self, word: &WordUnits) -> String {
        word.morphemes
            .iter()
            .find(|morpheme| morpheme.kind == MorphemeKind::Root)
            .or_else(|| word.morphemes.first())
            .map(|morpheme| morpheme.form.clone())
            .unwrap_or_else(|| word.form.clone())
    }

    fn features(&self, word: &WordUnits) -> Vec<Feature> {
        self.analyze_form(&word.form)
            .map(|(_, _, _, features)| features)
            .unwrap_or_default()
    }
}
