use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use uast_core::{LanguageError, LanguageTag};

use super::LanguagePack;
use super::language_pack::merge_lexeme;
use crate::{
    Catalog, JapaneseMorphology, KoreanMorphology, LanguageProfile, LanguageResources,
    NaturalLanguageParser, SentenceAnalysis,
};

/// A multi-language collection of loaded [`LanguagePack`]s with optional
/// fallback to the built-in seed catalogs and profiles.
///
/// Packs are merged per language tag in deterministic load order so callers can
/// combine morphology packs, concept packs, and domain lexicons for any of the
/// languages in [`LanguageRegistry`](uast_core::LanguageRegistry).
#[derive(Debug, Clone, Default)]
pub struct PackStore {
    packs: BTreeMap<LanguageTag, LanguagePack>,
    use_builtins: bool,
}

impl PackStore {
    /// An empty pack store with no built-in seeds or profiles.
    pub fn new() -> Self {
        Self {
            packs: BTreeMap::new(),
            use_builtins: false,
        }
    }

    /// A pack store backed by the built-in seed catalogs and profiles, which
    /// loaded packs extend and override.
    pub fn with_builtins() -> Self {
        Self {
            packs: BTreeMap::new(),
            use_builtins: true,
        }
    }

    /// Adds or merges `pack` into the store.
    pub fn add(&mut self, pack: LanguagePack) {
        let key = pack.metadata.language.clone();
        match self.packs.get_mut(&key) {
            Some(existing) => existing.merge(pack),
            None => {
                self.packs.insert(key, pack);
            }
        }
    }

    /// Loads one JSON [`LanguagePack`] from `path` and adds it to the store.
    pub fn load_file(&mut self, path: impl AsRef<Path>) -> Result<(), LanguageError> {
        let pack = LanguagePack::from_file(path)?;
        self.add(pack);
        Ok(())
    }

    /// Loads every `*.json` pack file directly inside `dir` in sorted path
    /// order. Returns the number of pack files loaded.
    pub fn load_dir(&mut self, dir: impl AsRef<Path>) -> Result<usize, LanguageError> {
        let dir = dir.as_ref();
        let entries = std::fs::read_dir(dir).map_err(|error| {
            LanguageError::new(format!(
                "cannot read pack directory {}: {error}",
                dir.display()
            ))
        })?;
        let mut paths: Vec<PathBuf> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                LanguageError::new(format!(
                    "cannot inspect pack directory {}: {error}",
                    dir.display()
                ))
            })?;
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .and_then(std::ffi::OsStr::to_str)
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            {
                paths.push(path);
            }
        }
        paths.sort();
        for path in &paths {
            self.load_file(path)?;
        }
        Ok(paths.len())
    }

    /// Loads either a single JSON pack file or all `*.json` packs in a
    /// directory.
    pub fn load_path(&mut self, path: impl AsRef<Path>) -> Result<usize, LanguageError> {
        let path = path.as_ref();
        if path.is_dir() {
            self.load_dir(path)
        } else {
            self.load_file(path)?;
            Ok(1)
        }
    }

    /// All loaded packs in canonical tag order.
    pub fn packs(&self) -> impl Iterator<Item = &LanguagePack> {
        self.packs.values()
    }

    /// Whether the store holds any caller-loaded packs.
    pub fn has_loaded_packs(&self) -> bool {
        !self.packs.is_empty()
    }

    /// All languages that currently have both lexical data and a grammatical
    /// profile in this store.
    pub fn languages(&self) -> Vec<LanguageTag> {
        let mut tags: Vec<LanguageTag> = Vec::new();
        if self.use_builtins {
            tags.extend(LanguageProfile::languages());
        }
        for (tag, pack) in &self.packs {
            if pack.resolved_profile().is_some() && !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
        tags.sort();
        tags
    }

    /// Resolves the merged catalog and grammatical profile for `language`.
    ///
    /// Pack entries take precedence over built-in seed entries, and exact
    /// dialect packs extend base-language packs.
    pub fn language_resources(&self, language: &LanguageTag) -> Option<(Catalog, LanguageProfile)> {
        let base = base_tag(language);
        let exact_pack = self.packs.get(language);
        let base_pack = (base != *language).then(|| self.packs.get(&base)).flatten();

        let profile = exact_pack
            .and_then(|pack| pack.profile.clone())
            .or_else(|| base_pack.and_then(|pack| pack.profile.clone()))
            .or_else(|| {
                self.use_builtins
                    .then(|| LanguageProfile::for_language(language))
                    .flatten()
            })?;

        let mut catalog = Catalog::default();
        if let Some(pack) = exact_pack {
            for entry in &pack.catalog.lexicon {
                merge_lexeme(&mut catalog.lexicon, entry.clone());
            }
        }
        if let Some(pack) = base_pack {
            for entry in &pack.catalog.lexicon {
                merge_lexeme(&mut catalog.lexicon, entry.clone());
            }
        }
        if self.use_builtins
            && let Some(seed) = Catalog::seed_for(language)
        {
            for entry in seed.lexicon {
                merge_lexeme(&mut catalog.lexicon, entry);
            }
        }
        if catalog.lexicon.is_empty() && exact_pack.is_none() && base_pack.is_none() {
            return None;
        }
        Some((catalog.with_languages(), profile))
    }

    /// Whether both `from` and `into` have distinct base languages and
    /// resolved resources in this store.
    pub fn supports_pair(&self, from: &LanguageTag, into: &LanguageTag) -> bool {
        base_tag(from) != base_tag(into)
            && self.language_resources(from).is_some()
            && self.language_resources(into).is_some()
    }

    /// Detects the language of `text` using built-in detection (when enabled)
    /// and a merged catalog of all loaded packs.
    pub fn detect_language(&self, text: &str) -> Option<LanguageTag> {
        if self.packs.is_empty() {
            return self
                .use_builtins
                .then(|| crate::translation::detected_language(text))
                .flatten();
        }
        let mut merged = if self.use_builtins {
            let mut catalog = Catalog::builtin().clone();
            for seed in LanguageProfile::languages()
                .iter()
                .filter_map(Catalog::seed_for)
            {
                for entry in seed.lexicon {
                    merge_lexeme(&mut catalog.lexicon, entry);
                }
            }
            catalog
        } else {
            Catalog::default()
        };
        for pack in self.packs.values() {
            for entry in &pack.catalog.lexicon {
                merge_lexeme(&mut merged.lexicon, entry.clone());
            }
        }
        merged = merged.with_languages();
        let analysis = NaturalLanguageParser::parse_with(&merged, text);
        analysis
            .best()
            .filter(|best| analysis.is_decided() && best.lexicon_matches > 0)
            .map(|best| best.tag().clone())
    }

    /// Reads one sentence in `from` using this store's resolved resources.
    pub fn read_sentence(
        &self,
        text: &str,
        from: &LanguageTag,
    ) -> Result<SentenceAnalysis, LanguageError> {
        if self.use_builtins
            && !self.packs.contains_key(from)
            && !self.packs.contains_key(&base_tag(from))
        {
            return SentenceAnalysis::read(text, from);
        }
        let (catalog, profile) = self.language_resources(from).ok_or_else(|| {
            LanguageError::new(format!("no language pack or profile available for {from}"))
        })?;
        let resources = LanguageResources {
            language: from,
            catalog: &catalog,
            profile: &profile,
        };
        if base_tag(from).as_str() == "ja" {
            let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
            SentenceAnalysis::read_with_morphology(text, resources, &morphology)
        } else if base_tag(from).as_str() == "ko" {
            let morphology = KoreanMorphology::new(&catalog, &profile.case_marking);
            SentenceAnalysis::read_with_morphology(text, resources, &morphology)
        } else {
            SentenceAnalysis::read_with_language_data(text, resources)
        }
    }

    /// Reads, transfers via shared concepts (plus any explicit lemma overrides),
    /// and realizes one sentence from `from` into `into`.
    pub fn translate_sentence(
        &self,
        text: &str,
        from: &LanguageTag,
        into: &LanguageTag,
        words: &[(String, String)],
    ) -> Result<String, LanguageError> {
        let (source_catalog, source_profile) = self.language_resources(from).ok_or_else(|| {
            LanguageError::new(format!("no language pack or profile available for {from}"))
        })?;
        let (target_catalog, target_profile) = self.language_resources(into).ok_or_else(|| {
            LanguageError::new(format!("no language pack or profile available for {into}"))
        })?;
        let analysis = if self.use_builtins
            && !self.packs.contains_key(from)
            && !self.packs.contains_key(&base_tag(from))
        {
            SentenceAnalysis::read(text, from)?
        } else {
            let source_resources = LanguageResources {
                language: from,
                catalog: &source_catalog,
                profile: &source_profile,
            };
            if base_tag(from).as_str() == "ja" {
                let morphology =
                    JapaneseMorphology::new(&source_catalog, &source_profile.case_marking);
                SentenceAnalysis::read_with_morphology(text, source_resources, &morphology)?
            } else if base_tag(from).as_str() == "ko" {
                let morphology =
                    KoreanMorphology::new(&source_catalog, &source_profile.case_marking);
                SentenceAnalysis::read_with_morphology(text, source_resources, &morphology)?
            } else {
                SentenceAnalysis::read_with_language_data(text, source_resources)?
            }
        };
        analysis.realize_with_language_data(
            LanguageResources {
                language: from,
                catalog: &source_catalog,
                profile: &source_profile,
            },
            LanguageResources {
                language: into,
                catalog: &target_catalog,
                profile: &target_profile,
            },
            words,
        )
    }
}

fn base_tag(tag: &LanguageTag) -> LanguageTag {
    tag.as_str()
        .split('-')
        .next()
        .unwrap_or(tag.as_str())
        .parse()
        .unwrap_or_else(|_| tag.clone())
}
