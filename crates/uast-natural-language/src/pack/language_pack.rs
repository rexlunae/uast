use std::path::Path;

use serde::{Deserialize, Serialize};
use uast_core::{ConceptId, DependencyAnalysis, Inflection, LanguageError, Lexeme, UPos};

use super::PackMetadata;
use super::unimorph::parse_unimorph_tags;
use crate::{Catalog, LanguageProfile};

/// A loadable, license-tracked linguistic data pack for one language.
///
/// A pack bundles a [`Catalog`] (lexicon, inflections, frequencies, valency,
/// and [`ConceptId`] links) with optional grammatical [`LanguageProfile`] rules
/// and explicit [`PackMetadata`]. Callers can build packs from Universal
/// Dependencies CoNLL-U treebanks, UniMorph morphological paradigm tables, and
/// concept-link TSV files, serialize them to JSON, and load them into a
/// [`PackStore`](super::PackStore) without recompiling Rust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguagePack {
    pub metadata: PackMetadata,
    pub catalog: Catalog,
    /// Optional grammatical profile. When `None`, built-in profiles are
    /// consulted via [`LanguageProfile::for_language`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<LanguageProfile>,
}

impl LanguagePack {
    /// Creates an empty pack for `metadata`.
    pub fn new(metadata: PackMetadata) -> Self {
        Self {
            metadata,
            catalog: Catalog::default(),
            profile: None,
        }
    }

    /// Attaches an explicit grammatical profile to this pack.
    pub fn with_profile(mut self, profile: LanguageProfile) -> Self {
        self.profile = Some(profile);
        self
    }

    /// Resolves the grammatical profile for this pack's language, preferring
    /// the pack's own profile and falling back to built-in profiles.
    pub fn resolved_profile(&self) -> Option<LanguageProfile> {
        self.profile
            .clone()
            .or_else(|| LanguageProfile::for_language(&self.metadata.language))
    }

    /// Serializes this pack as JSON.
    pub fn to_json(&self) -> Result<String, LanguageError> {
        serde_json::to_string_pretty(self)
            .map_err(|error| LanguageError::new(format!("cannot serialize language pack: {error}")))
    }

    /// Parses a pack from JSON and ensures its language metadata is populated.
    pub fn from_json(text: &str) -> Result<Self, LanguageError> {
        let mut pack: Self = serde_json::from_str(text)
            .map_err(|error| LanguageError::new(format!("cannot parse language pack: {error}")))?;
        pack.catalog = pack.catalog.with_languages();
        Ok(pack)
    }

    /// Loads a JSON pack from `path`.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, LanguageError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|error| {
            LanguageError::new(format!(
                "cannot read language pack {}: {error}",
                path.display()
            ))
        })?;
        Self::from_json(&text)
    }

    /// Writes this pack as JSON to `path`.
    pub fn write_file(&self, path: impl AsRef<Path>) -> Result<(), LanguageError> {
        let path = path.as_ref();
        let json = self.to_json()?;
        std::fs::write(path, json).map_err(|error| {
            LanguageError::new(format!(
                "cannot write language pack {}: {error}",
                path.display()
            ))
        })
    }

    /// Merges `other`'s lexicon, language records, and profile (if this pack has
    /// none) into `self`.
    pub fn merge(&mut self, other: LanguagePack) {
        if self.profile.is_none() {
            self.profile = other.profile;
        }
        for language in other.catalog.languages {
            if !self
                .catalog
                .languages
                .iter()
                .any(|known| known.code == language.code)
            {
                self.catalog.languages.push(language);
            }
        }
        for entry in other.catalog.lexicon {
            merge_lexeme(&mut self.catalog.lexicon, entry);
        }
        self.catalog = std::mem::take(&mut self.catalog).with_languages();
    }

    /// Ingests Universal Dependencies CoNLL-U sentences, learning lexemes,
    /// inflections, corpus frequencies, and verb valency into this pack.
    ///
    /// Returns the number of sentence blocks imported.
    pub fn import_conllu(&mut self, conllu: &str) -> Result<usize, LanguageError> {
        let mut analyses = Vec::new();
        let mut block = String::new();
        for line in conllu.lines() {
            if line.trim().is_empty() {
                if !block.trim().is_empty() {
                    analyses.push(DependencyAnalysis::from_conllu(&block)?);
                    block.clear();
                }
            } else {
                block.push_str(line);
                block.push('\n');
            }
        }
        if !block.trim().is_empty() {
            analyses.push(DependencyAnalysis::from_conllu(&block)?);
        }
        let learned = Catalog::learned(&analyses, &self.metadata.language);
        for entry in learned.lexicon {
            merge_lexeme(&mut self.catalog.lexicon, entry);
        }
        self.catalog = std::mem::take(&mut self.catalog).with_languages();
        Ok(analyses.len())
    }

    /// Ingests a UniMorph 3-column TSV (`lemma\tform\tfeatures`), merging
    /// morphological paradigms into this pack's catalog.
    ///
    /// Blank lines and `#` comments are skipped. Returns the number of
    /// inflection rows imported.
    pub fn import_unimorph(&mut self, tsv: &str) -> Result<usize, LanguageError> {
        let mut count = 0usize;
        for (line_no, raw) in tsv.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            let [lemma, form, tags] = parts[..] else {
                return Err(LanguageError::new(format!(
                    "UniMorph line {} does not have 3 tab-separated columns: {line:?}",
                    line_no + 1
                )));
            };
            let (upos, features) = parse_unimorph_tags(tags)?;
            let lexeme = Lexeme {
                headword: lemma.trim().to_string(),
                language: self.metadata.language.clone(),
                upos: Some(upos),
                inflections: vec![Inflection {
                    form: form.trim().to_string(),
                    features,
                    dialect: None,
                }],
                ..Lexeme::default()
            };
            merge_lexeme(&mut self.catalog.lexicon, lexeme);
            count += 1;
        }
        self.catalog = std::mem::take(&mut self.catalog).with_languages();
        Ok(count)
    }

    /// Ingests a concept-link TSV (`lemma\tconcept_id[\tupos]`), linking
    /// lexemes in this pack to language-neutral [`ConceptId`]s.
    ///
    /// Blank lines and `#` comments are skipped. Returns the number of links
    /// imported.
    pub fn import_concept_tsv(&mut self, tsv: &str) -> Result<usize, LanguageError> {
        let mut count = 0usize;
        for (line_no, raw) in tsv.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            let (lemma, concept_str, upos) = match parts.as_slice() {
                [lemma, concept] => (*lemma, *concept, None),
                [lemma, concept, upos] => (*lemma, *concept, Some(upos.trim().parse::<UPos>()?)),
                _ => {
                    return Err(LanguageError::new(format!(
                        "concept TSV line {} must have 2 or 3 tab-separated columns: {line:?}",
                        line_no + 1
                    )));
                }
            };
            let concept: ConceptId = concept_str.trim().parse()?;
            let lexeme = Lexeme {
                headword: lemma.trim().to_string(),
                language: self.metadata.language.clone(),
                upos,
                concepts: vec![concept],
                ..Lexeme::default()
            };
            merge_lexeme(&mut self.catalog.lexicon, lexeme);
            count += 1;
        }
        self.catalog = std::mem::take(&mut self.catalog).with_languages();
        Ok(count)
    }
}

/// Merges `incoming` into `lexicon` when an entry with the same language,
/// headword, and compatible part of speech already exists; otherwise appends.
pub(super) fn merge_lexeme(lexicon: &mut Vec<Lexeme>, incoming: Lexeme) {
    if let Some(existing) = lexicon.iter_mut().find(|entry| {
        entry.language == incoming.language
            && entry.headword == incoming.headword
            && (entry.upos == incoming.upos || entry.upos.is_none() || incoming.upos.is_none())
    }) {
        if existing.upos.is_none() {
            existing.upos = incoming.upos;
        }
        existing.frequency = existing.frequency.saturating_add(incoming.frequency);
        if existing.valency == uast_core::Valency::Unknown {
            existing.valency = incoming.valency;
        }
        for concept in incoming.concepts {
            if !existing.concepts.contains(&concept) {
                existing.concepts.push(concept);
            }
        }
        for spelling in incoming.spellings {
            if !existing.spellings.contains(&spelling) {
                existing.spellings.push(spelling);
            }
        }
        for inflection in incoming.inflections {
            if !existing
                .inflections
                .iter()
                .any(|seen| seen.form == inflection.form && seen.features == inflection.features)
            {
                existing.inflections.push(inflection);
            }
        }
    } else {
        lexicon.push(incoming);
    }
}
