use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use uast_core::{Dialect, LanguageError, LanguageTag, Spelling};

use super::LanguagePack;
use super::language_pack::{merge_lexemes, merge_lower_tier_lexemes};
use crate::{
    Catalog, JapaneseMorphology, KoreanMorphology, LanguageProfile, LanguageResources,
    NaturalLanguageParser, SentenceAnalysis,
};

type CachedResources = Option<Arc<(Catalog, LanguageProfile)>>;

/// A multi-language collection of loaded [`LanguagePack`]s with optional
/// fallback to the built-in seed catalogs and profiles.
///
/// Packs are merged per language tag in deterministic load order so callers can
/// combine morphology packs, concept packs, and domain lexicons for any of the
/// languages in [`LanguageRegistry`](uast_core::LanguageRegistry). Resolved
/// per-language catalogs and the merged detection catalog are cached and
/// invalidated automatically whenever a new pack is added.
#[derive(Debug, Default)]
pub struct PackStore {
    packs: BTreeMap<LanguageTag, LanguagePack>,
    use_builtins: bool,
    resources_cache: RwLock<BTreeMap<LanguageTag, CachedResources>>,
    detection_catalog: RwLock<Option<Arc<Catalog>>>,
}

impl Clone for PackStore {
    fn clone(&self) -> Self {
        Self {
            packs: self.packs.clone(),
            use_builtins: self.use_builtins,
            resources_cache: RwLock::new(BTreeMap::new()),
            detection_catalog: RwLock::new(None),
        }
    }
}

impl PackStore {
    /// An empty pack store with no built-in seeds or profiles.
    pub fn new() -> Self {
        Self {
            packs: BTreeMap::new(),
            use_builtins: false,
            resources_cache: RwLock::new(BTreeMap::new()),
            detection_catalog: RwLock::new(None),
        }
    }

    /// A pack store backed by the built-in seed catalogs and profiles, which
    /// loaded packs extend and override.
    pub fn with_builtins() -> Self {
        Self {
            packs: BTreeMap::new(),
            use_builtins: true,
            resources_cache: RwLock::new(BTreeMap::new()),
            detection_catalog: RwLock::new(None),
        }
    }

    fn invalidate_caches(&self) {
        if let Ok(mut cache) = self.resources_cache.write() {
            cache.clear();
        }
        if let Ok(mut catalog) = self.detection_catalog.write() {
            *catalog = None;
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
        self.invalidate_caches();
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

    /// Resolves and caches the merged catalog and grammatical profile for `language`.
    ///
    /// Pack entries take precedence over built-in seed entries, and exact
    /// dialect packs extend base-language packs by merging into the same
    /// normalized tag so dialect concept links keep base inflections and UPos.
    fn cached_resources(&self, language: &LanguageTag) -> CachedResources {
        if let Ok(cache) = self.resources_cache.read()
            && let Some(hit) = cache.get(language)
        {
            return hit.clone();
        }
        let resolved = self.build_language_resources(language).map(Arc::new);
        if let Ok(mut cache) = self.resources_cache.write() {
            cache.insert(language.clone(), resolved.clone());
        }
        resolved
    }

    fn build_language_resources(
        &self,
        language: &LanguageTag,
    ) -> Option<(Catalog, LanguageProfile)> {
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
        let tiers: Vec<Vec<uast_core::Lexeme>> = [
            exact_pack.map(|pack| pack.catalog.lexicon.clone()),
            base_pack.map(|pack| pack.catalog.lexicon.clone()),
            self.use_builtins
                .then(|| Catalog::seed_for(language).map(|seed| seed.lexicon))
                .flatten(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let mut has_any_tier = false;
        for mut tier in tiers {
            for entry in &mut tier {
                entry.language = language.clone();
            }
            let mut coalesced = Vec::new();
            merge_lexemes(&mut coalesced, tier);
            if !has_any_tier {
                catalog.lexicon = coalesced;
                has_any_tier = true;
            } else {
                merge_lower_tier_lexemes(&mut catalog.lexicon, coalesced);
            }
        }
        if catalog.lexicon.is_empty() && exact_pack.is_none() && base_pack.is_none() {
            return None;
        }
        Some((catalog.with_languages(), profile))
    }

    /// Resolves the merged catalog and grammatical profile for `language`.
    ///
    /// Pack entries take precedence over built-in seed entries, and exact
    /// dialect packs extend base-language packs.
    pub fn language_resources(&self, language: &LanguageTag) -> Option<(Catalog, LanguageProfile)> {
        self.cached_resources(language)
            .map(|entry| entry.as_ref().clone())
    }

    /// Whether both `from` and `into` have distinct base languages and
    /// resolved resources in this store.
    pub fn supports_pair(&self, from: &LanguageTag, into: &LanguageTag) -> bool {
        base_tag(from) != base_tag(into)
            && self.cached_resources(from).is_some()
            && self.cached_resources(into).is_some()
    }

    fn cached_detection_catalog(&self) -> Arc<Catalog> {
        if let Ok(guard) = self.detection_catalog.read()
            && let Some(catalog) = guard.as_ref()
        {
            return Arc::clone(catalog);
        }
        let built = Arc::new(self.build_detection_catalog());
        if let Ok(mut guard) = self.detection_catalog.write() {
            *guard = Some(Arc::clone(&built));
        }
        built
    }

    fn build_detection_catalog(&self) -> Catalog {
        let mut merged = if self.use_builtins {
            Catalog::builtin().clone()
        } else {
            Catalog::default()
        };
        let mut incoming = Vec::new();
        if self.use_builtins {
            for seed in LanguageProfile::languages()
                .iter()
                .filter_map(Catalog::seed_for)
            {
                incoming.extend(seed.lexicon);
            }
        }
        let mut form_owners: HashMap<(LanguageTag, String), HashSet<LanguageTag>> = HashMap::new();
        let record_owner = |owners: &mut HashMap<(LanguageTag, String), HashSet<LanguageTag>>,
                            entry: &uast_core::Lexeme| {
            let base = base_tag(&entry.language);
            let owner = entry.language.clone();
            owners
                .entry((base.clone(), entry.headword.to_lowercase()))
                .or_default()
                .insert(owner.clone());
            for inflection in &entry.inflections {
                owners
                    .entry((base.clone(), inflection.form.to_lowercase()))
                    .or_default()
                    .insert(owner.clone());
            }
            for spelling in &entry.spellings {
                owners
                    .entry((base.clone(), spelling.form.to_lowercase()))
                    .or_default()
                    .insert(owner.clone());
            }
        };
        for entry in &merged.lexicon {
            record_owner(&mut form_owners, entry);
        }
        for entry in &incoming {
            record_owner(&mut form_owners, entry);
        }
        for pack in self.packs.values() {
            for entry in &pack.catalog.lexicon {
                record_owner(&mut form_owners, entry);
            }
        }

        let mut dialect_tags: Vec<(LanguageTag, LanguageTag)> = Vec::new();
        for pack in self.packs.values() {
            for entry in &pack.catalog.lexicon {
                let mut entry = entry.clone();
                let base = base_tag(&entry.language);
                if base != entry.language {
                    // Only tag forms unique to this regional pack as dialect
                    // evidence; forms shared across multiple regional packs or
                    // with the base language vote for the base language only.
                    let dialect_tag = entry.language.clone();
                    dialect_tags.push((base.clone(), dialect_tag.clone()));
                    let is_unique = |form: &str| {
                        form_owners
                            .get(&(base.clone(), form.to_lowercase()))
                            .is_some_and(|owners| {
                                owners.len() == 1 && owners.contains(&dialect_tag)
                            })
                    };
                    for spelling in &mut entry.spellings {
                        if spelling.dialect.is_none() && is_unique(&spelling.form) {
                            spelling.dialect = Some(dialect_tag.clone());
                        }
                    }
                    if is_unique(&entry.headword)
                        && !entry.spellings.iter().any(|s| {
                            s.form == entry.headword && s.dialect.as_ref() == Some(&dialect_tag)
                        })
                    {
                        entry.spellings.push(Spelling {
                            form: entry.headword.clone(),
                            dialect: Some(dialect_tag.clone()),
                        });
                    }
                    for inflection in &mut entry.inflections {
                        if inflection.dialect.is_none() && is_unique(&inflection.form) {
                            inflection.dialect = Some(dialect_tag.clone());
                        }
                    }
                    if is_unique(&entry.headword)
                        && !entry
                            .inflections
                            .iter()
                            .any(|inf| inf.form == entry.headword)
                    {
                        entry.inflections.push(uast_core::Inflection {
                            form: entry.headword.clone(),
                            features: Vec::new(),
                            dialect: Some(dialect_tag.clone()),
                        });
                    }
                    entry.language = base;
                }
                incoming.push(entry);
            }
        }
        merge_lexemes(&mut merged.lexicon, incoming);
        merged = merged.with_languages();
        for (base, dialect_tag) in dialect_tags {
            if let Some(language) = merged
                .languages
                .iter_mut()
                .find(|language| language.code == base)
                && !language
                    .dialects
                    .iter()
                    .any(|dialect| dialect.tag == dialect_tag)
            {
                language.dialects.push(Dialect {
                    name: dialect_tag.as_str().to_string(),
                    tag: dialect_tag,
                });
            }
        }
        merged
    }

    /// Detects the language of `text` using built-in detection (when enabled)
    /// and a cached merged catalog of all loaded packs.
    pub fn detect_language(&self, text: &str) -> Option<LanguageTag> {
        if self.packs.is_empty() {
            return self
                .use_builtins
                .then(|| crate::translation::detected_language(text))
                .flatten();
        }
        let merged = self.cached_detection_catalog();
        let analysis = NaturalLanguageParser::parse_with(&merged, text);
        analysis
            .best()
            .filter(|best| analysis.is_decided() && best.lexicon_matches > 0)
            .map(|best| {
                best.path
                    .dialect
                    .as_ref()
                    .filter(|dialect| self.packs.contains_key(&dialect.tag))
                    .map_or_else(|| best.tag().clone(), |dialect| dialect.tag.clone())
            })
    }

    /// Reads one sentence in `from` using this store's resolved resources.
    pub fn read_sentence(
        &self,
        text: &str,
        from: &LanguageTag,
    ) -> Result<SentenceAnalysis, LanguageError> {
        if self.use_builtins
            && let Some(company) = SentenceAnalysis::read_company(text, from)
        {
            return Ok(company);
        }
        if self.use_builtins
            && !self.packs.contains_key(from)
            && !self.packs.contains_key(&base_tag(from))
        {
            return SentenceAnalysis::read(text, from);
        }
        let resolved = self.cached_resources(from).ok_or_else(|| {
            LanguageError::new(format!("no language pack or profile available for {from}"))
        })?;
        let (catalog, profile) = resolved.as_ref();
        let resources = LanguageResources {
            language: from,
            catalog,
            profile,
        };
        if base_tag(from).as_str() == "ja" {
            let morphology = JapaneseMorphology::new(catalog, &profile.case_marking);
            SentenceAnalysis::read_with_morphology(text, resources, &morphology)
        } else if base_tag(from).as_str() == "ko" {
            let morphology = KoreanMorphology::new(catalog, &profile.case_marking);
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
        let source = self.cached_resources(from).ok_or_else(|| {
            LanguageError::new(format!("no language pack or profile available for {from}"))
        })?;
        let target = self.cached_resources(into).ok_or_else(|| {
            LanguageError::new(format!("no language pack or profile available for {into}"))
        })?;
        let (source_catalog, source_profile) = source.as_ref();
        let (target_catalog, target_profile) = target.as_ref();
        let analysis = if self.use_builtins
            && let Some(company) = SentenceAnalysis::read_company(text, from)
        {
            company
        } else if self.use_builtins
            && !self.packs.contains_key(from)
            && !self.packs.contains_key(&base_tag(from))
        {
            SentenceAnalysis::read(text, from)?
        } else {
            let source_resources = LanguageResources {
                language: from,
                catalog: source_catalog,
                profile: source_profile,
            };
            if base_tag(from).as_str() == "ja" {
                let morphology =
                    JapaneseMorphology::new(source_catalog, &source_profile.case_marking);
                SentenceAnalysis::read_with_morphology(text, source_resources, &morphology)?
            } else if base_tag(from).as_str() == "ko" {
                let morphology =
                    KoreanMorphology::new(source_catalog, &source_profile.case_marking);
                SentenceAnalysis::read_with_morphology(text, source_resources, &morphology)?
            } else {
                SentenceAnalysis::read_with_language_data(text, source_resources)?
            }
        };
        analysis.realize_with_language_data(
            LanguageResources {
                language: from,
                catalog: source_catalog,
                profile: source_profile,
            },
            LanguageResources {
                language: into,
                catalog: target_catalog,
                profile: target_profile,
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
