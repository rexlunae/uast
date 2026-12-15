use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uast_core::{
    ConceptId, DependencyAnalysis, Inflection, LanguageError, LanguageTag, Lexeme, UPos,
};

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
    /// Additional pack metadata preserved when multiple packs are merged, so
    /// exporting a merged pack retains every contributor's license and source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contributors: Vec<PackMetadata>,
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
            contributors: Vec::new(),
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

    /// Parses a pack from JSON, validates profile invariants, and ensures its
    /// language metadata is populated.
    pub fn from_json(text: &str) -> Result<Self, LanguageError> {
        let mut pack: Self = serde_json::from_str(text)
            .map_err(|error| LanguageError::new(format!("cannot parse language pack: {error}")))?;
        if let Some(profile) = &pack.profile {
            for fusion in &profile.fusions {
                if fusion.token.trim().is_empty() || fusion.forms.is_empty() {
                    return Err(LanguageError::new(format!(
                        "language pack profile has an invalid fusion {:?}",
                        fusion.token
                    )));
                }
            }
        }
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

    /// Merges `other`'s lexicon, language records, contributor metadata, and
    /// profile (if this pack has none) into `self`.
    pub fn merge(&mut self, other: LanguagePack) {
        if self.profile.is_none() {
            self.profile = other.profile;
        }
        for meta in std::iter::once(other.metadata).chain(other.contributors) {
            if meta != self.metadata && !self.contributors.contains(&meta) {
                self.contributors.push(meta);
            }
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
        merge_lexemes(&mut self.catalog.lexicon, other.catalog.lexicon);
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
        merge_lexemes(&mut self.catalog.lexicon, learned.lexicon);
        self.catalog = std::mem::take(&mut self.catalog).with_languages();
        Ok(analyses.len())
    }

    /// Ingests a UniMorph 3-column TSV (`lemma\tform\tfeatures`), merging
    /// morphological paradigms into this pack's catalog.
    ///
    /// Blank lines and `#` comments are skipped. Returns the number of
    /// inflection rows imported.
    pub fn import_unimorph(&mut self, tsv: &str) -> Result<usize, LanguageError> {
        let mut incoming = Vec::new();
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
            incoming.push(Lexeme {
                headword: lemma.trim().to_string(),
                language: self.metadata.language.clone(),
                upos: Some(upos),
                inflections: vec![Inflection {
                    form: form.trim().to_string(),
                    features,
                    dialect: None,
                }],
                ..Lexeme::default()
            });
        }
        let count = incoming.len();
        merge_lexemes(&mut self.catalog.lexicon, incoming);
        self.catalog = std::mem::take(&mut self.catalog).with_languages();
        Ok(count)
    }

    /// Ingests a concept-link TSV (`lemma\tconcept_id[\tupos]`), linking
    /// lexemes in this pack to language-neutral [`ConceptId`]s.
    ///
    /// Blank lines and `#` comments are skipped. Returns the number of links
    /// imported.
    pub fn import_concept_tsv(&mut self, tsv: &str) -> Result<usize, LanguageError> {
        let mut incoming = Vec::new();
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
            incoming.push(Lexeme {
                headword: lemma.trim().to_string(),
                language: self.metadata.language.clone(),
                upos,
                concepts: vec![concept],
                ..Lexeme::default()
            });
        }
        let count = incoming.len();
        merge_lexemes(&mut self.catalog.lexicon, incoming);
        self.catalog = std::mem::take(&mut self.catalog).with_languages();
        Ok(count)
    }

    /// Ingests an Open Multilingual Wordnet (OMW) tab-separated lexicon
    /// (`synset_id\trelation\tvalue`, or 4-column indexed metadata rows such as
    /// `synset_id\tjpn:def\t0\tdefinition`), linking lemmas in this pack to
    /// shared WordNet [`ConceptId`]s (`wn:<synset_id>`) and inferring `UPos`
    /// from the synset suffix (`-n` -> `Noun`, `-v` -> `Verb`, `-a`/`-s` ->
    /// `Adj`, `-r` -> `Adv`).
    ///
    /// Blank lines, `#` comments, and non-lemma metadata rows (such as `:def`
    /// or `:exe`, whether 3- or 4-column) are skipped before lemma payload
    /// validation. Returns the number of lemma-concept links imported.
    pub fn import_omw_tab(&mut self, tab: &str) -> Result<usize, LanguageError> {
        let mut incoming = Vec::new();
        for (line_no, raw) in tab.lines().enumerate() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let line = raw.trim_end_matches(['\r', '\n']);
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return Err(LanguageError::new(format!(
                    "OMW line {} does not have tab-separated synset and relation columns: {line:?}",
                    line_no + 1
                )));
            }
            let relation = parts[1].trim();
            if !relation.ends_with(":lemma") && relation != "lemma" {
                continue;
            }
            let [synset_raw, _, value_raw] = parts.as_slice() else {
                return Err(LanguageError::new(format!(
                    "OMW lemma line {} does not have 3 tab-separated columns: {line:?}",
                    line_no + 1
                )));
            };
            let synset = synset_raw.trim();
            let upos = match synset.rsplit_once('-').map(|(_, pos)| pos) {
                Some("n") => UPos::Noun,
                Some("v") => UPos::Verb,
                Some("a" | "s") => UPos::Adj,
                Some("r") => UPos::Adv,
                _ => {
                    return Err(LanguageError::new(format!(
                        "OMW line {} has unrecognized synset POS suffix: {synset:?}",
                        line_no + 1
                    )));
                }
            };
            let lemma = value_raw.trim();
            if lemma.is_empty() {
                continue;
            }
            let concept: ConceptId = format!("wn:{synset}").parse()?;
            incoming.push(Lexeme {
                headword: lemma.to_string(),
                language: self.metadata.language.clone(),
                upos: Some(upos),
                concepts: vec![concept],
                ..Lexeme::default()
            });
        }
        let count = incoming.len();
        merge_lexemes(&mut self.catalog.lexicon, incoming);
        self.catalog = std::mem::take(&mut self.catalog).with_languages();
        Ok(count)
    }
}

/// Merges a batch of `incoming` lexemes into `lexicon` in amortized linear
/// time using a `(language, headword)` bucket index.
///
/// Entries that both carry inflections and disjoint explicit concepts represent
/// distinct same-POS homograph senses (for example, masculine vs. feminine
/// `capital`) and are preserved as separate entries rather than collapsed.
pub(super) fn merge_lexemes(lexicon: &mut Vec<Lexeme>, incoming: impl IntoIterator<Item = Lexeme>) {
    let mut index: HashMap<(LanguageTag, String), Vec<usize>> = HashMap::new();
    for (at, entry) in lexicon.iter().enumerate() {
        index
            .entry((entry.language.clone(), entry.headword.clone()))
            .or_default()
            .push(at);
    }
    for entry in incoming {
        let key = (entry.language.clone(), entry.headword.clone());
        let existing_pos = index.get(&key).and_then(|slots| {
            slots.iter().copied().find(|&slot| {
                let current = &lexicon[slot];
                let upos_ok =
                    current.upos == entry.upos || current.upos.is_none() || entry.upos.is_none();
                if !upos_ok {
                    return false;
                }
                let distinct_homograph = !current.concepts.is_empty()
                    && !entry.concepts.is_empty()
                    && !current.inflections.is_empty()
                    && !entry.inflections.is_empty()
                    && !current
                        .concepts
                        .iter()
                        .any(|concept| entry.concepts.contains(concept));
                !distinct_homograph
            })
        });
        if let Some(slot) = existing_pos {
            merge_into_lexeme(&mut lexicon[slot], entry, false);
        } else {
            let slot = lexicon.len();
            lexicon.push(entry);
            index.entry(key).or_default().push(slot);
        }
    }
}

/// Coalesces complementary rows within a single pack tier (for example, a
/// paradigm-only row and a concept-only row loaded from JSON) while preserving
/// distinct senses and avoiding row-order-dependent sense invention.
///
/// - Rows with disjoint explicit concepts are never merged, even when one row
///   has no inflections.
/// - An unlinked row (no explicit concepts) is attached to a concept-bearing
///   row only when there is a **unique** compatible concept-bearing sense in
///   the tier; when multiple senses exist, the unlinked row remains unlinked
///   regardless of row order.
pub(super) fn coalesce_tier_lexemes(tier: Vec<Lexeme>) -> Vec<Lexeme> {
    let mut entries: Vec<Option<Lexeme>> = tier.into_iter().map(Some).collect();
    let mut buckets: HashMap<(LanguageTag, String), Vec<usize>> = HashMap::new();
    for (idx, slot) in entries.iter().enumerate() {
        if let Some(entry) = slot {
            buckets
                .entry((entry.language.clone(), entry.headword.clone()))
                .or_default()
                .push(idx);
        }
    }

    for slots in buckets.values() {
        if slots.len() <= 1 {
            continue;
        }
        // Phase 1: merge duplicate rows that share an explicit concept or are
        // both unlinked (preserving the earliest slot index for each).
        for pos in 1..slots.len() {
            let idx = slots[pos];
            let Some(incoming) = entries[idx].as_ref() else {
                continue;
            };
            let incoming_unlinked = incoming.concepts.is_empty();
            let target = slots[..pos].iter().copied().find(|&earlier| {
                let Some(existing) = entries[earlier].as_ref() else {
                    return false;
                };
                let upos_ok = existing.upos == incoming.upos
                    || existing.upos.is_none()
                    || incoming.upos.is_none();
                if !upos_ok {
                    return false;
                }
                if incoming_unlinked {
                    existing.concepts.is_empty()
                } else {
                    !existing.concepts.is_empty()
                        && existing
                            .concepts
                            .iter()
                            .any(|concept| incoming.concepts.contains(concept))
                }
            });
            if let Some(earlier) = target
                && let Some(incoming) = entries[idx].take()
                && let Some(existing) = entries[earlier].as_mut()
            {
                merge_into_lexeme(existing, incoming, false);
            }
        }

        // Phase 2: attach each remaining unlinked row to a concept-bearing row
        // only when there is a unique compatible concept-bearing sense in this
        // bucket, independent of row order.
        for &idx in slots {
            let Some(unlinked_upos) = entries[idx]
                .as_ref()
                .filter(|entry| entry.concepts.is_empty())
                .map(|entry| entry.upos)
            else {
                continue;
            };
            let compatible_annotated: Vec<usize> = slots
                .iter()
                .copied()
                .filter(|&other| {
                    other != idx
                        && entries[other].as_ref().is_some_and(|existing| {
                            !existing.concepts.is_empty()
                                && (existing.upos == unlinked_upos
                                    || existing.upos.is_none()
                                    || unlinked_upos.is_none())
                        })
                })
                .collect();
            if let [target] = compatible_annotated.as_slice() {
                let keep = idx.min(*target);
                if let Some(unlinked) = entries[idx].take()
                    && let Some(mut annotated) = entries[*target].take()
                {
                    // Merge the unlinked payload into the concept-bearing row so
                    // explicit annotated inflections (e.g. `Mood=Imp`) keep first-match
                    // precedence, while keeping the merged entry at the earlier slot.
                    merge_into_lexeme(&mut annotated, unlinked, false);
                    entries[keep] = Some(annotated);
                }
            }
        }
    }

    entries.into_iter().flatten().collect()
}

/// Merges a lower-priority tier (such as a base pack or built-in seed) into a
/// higher-priority lexicon (such as an exact dialect pack).
///
/// Precedence applies strictly across tiers: separate same-POS homograph senses
/// already present within a tier remain distinct, and lower-tier entries only
/// extend matching higher-tier entries (preserving higher-tier concepts when
/// set) or append when absent from all higher tiers.
pub(super) fn merge_lower_tier_lexemes(
    higher: &mut Vec<Lexeme>,
    lower: impl IntoIterator<Item = Lexeme>,
) {
    let mut higher_index: HashMap<(LanguageTag, String), Vec<usize>> = HashMap::new();
    for (at, entry) in higher.iter().enumerate() {
        higher_index
            .entry((entry.language.clone(), entry.headword.clone()))
            .or_default()
            .push(at);
    }
    for entry in lower {
        let key = (entry.language.clone(), entry.headword.clone());
        let compatible: Vec<usize> = higher_index
            .get(&key)
            .map(|slots| {
                slots
                    .iter()
                    .copied()
                    .filter(|&slot| {
                        let current = &higher[slot];
                        current.upos == entry.upos || current.upos.is_none() || entry.upos.is_none()
                    })
                    .collect()
            })
            .unwrap_or_default();
        if compatible.is_empty() {
            // Absent from all higher tiers: append without collapsing multiple
            // homographs that coexist within this lower tier.
            higher.push(entry);
            continue;
        }
        let concept_match = (!entry.concepts.is_empty())
            .then(|| {
                let matches_concept = |slot: &usize| {
                    higher[*slot]
                        .concepts
                        .iter()
                        .any(|concept| entry.concepts.contains(concept))
                };
                compatible
                    .iter()
                    .copied()
                    .find(|slot| higher[*slot].upos == entry.upos && matches_concept(slot))
                    .or_else(|| compatible.iter().copied().find(matches_concept))
            })
            .flatten();
        let target_slot = concept_match.or_else(|| {
            let exact_upos: Vec<usize> = compatible
                .iter()
                .copied()
                .filter(|&slot| higher[slot].upos == entry.upos)
                .collect();
            let candidates = if !exact_upos.is_empty() {
                exact_upos
            } else {
                compatible
            };
            candidates
                .iter()
                .copied()
                .find(|&slot| higher[slot].concepts.is_empty())
                .or_else(|| (candidates.len() == 1).then_some(candidates[0]))
        });
        if let Some(slot) = target_slot {
            merge_into_lexeme(&mut higher[slot], entry, true);
        }
    }
}

fn merge_into_lexeme(existing: &mut Lexeme, incoming: Lexeme, prefer_existing_concepts: bool) {
    if existing.upos.is_none() {
        existing.upos = incoming.upos;
    }
    existing.frequency = existing.frequency.saturating_add(incoming.frequency);
    if existing.valency == uast_core::Valency::Unknown {
        existing.valency = incoming.valency;
    }
    let concepts_replaced = prefer_existing_concepts
        && !existing.concepts.is_empty()
        && !incoming.concepts.is_empty()
        && existing.concepts != incoming.concepts;
    if !(prefer_existing_concepts && !existing.concepts.is_empty()) {
        for concept in incoming.concepts {
            if !existing.concepts.contains(&concept) {
                existing.concepts.push(concept);
            }
        }
    }
    for spelling in incoming.spellings {
        if !existing.spellings.contains(&spelling) {
            existing.spellings.push(spelling);
        }
    }
    for inflection in incoming.inflections {
        let already_covered = existing.inflections.iter().any(|seen| {
            seen.form == inflection.form
                && (seen.features == inflection.features
                    || (concepts_replaced
                        && !seen.features.is_empty()
                        && seen.features.len() == inflection.features.len()
                        && seen.features.iter().all(|sf| {
                            inflection
                                .features
                                .iter()
                                .find(|inf_f| inf_f.name == sf.name)
                                .is_some_and(|inf_f| inf_f.covers(sf))
                        })))
        });
        if !already_covered {
            if !inflection.features.is_empty() {
                // Append the incoming marked form so existing marked forms keep
                // their precedence, then move any bare copies of the same
                // spelling behind it so `match_word` sees the features first.
                let incoming_lower = inflection.form.to_lowercase();
                let mut bare_copies = Vec::new();
                let mut kept = Vec::with_capacity(existing.inflections.len());
                for seen in existing.inflections.drain(..) {
                    if seen.features.is_empty() && seen.form.to_lowercase() == incoming_lower {
                        bare_copies.push(seen);
                    } else {
                        kept.push(seen);
                    }
                }
                existing.inflections = kept;
                existing.inflections.push(inflection);
                existing.inflections.extend(bare_copies);
            } else {
                existing.inflections.push(inflection);
            }
        }
    }
}
