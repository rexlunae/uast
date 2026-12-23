use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use uast_core::{
    Character, CharacterCategory, Component, ComponentRole, DependencyAnalysis, Dialect,
    GrammaticalCategory, Inflection, Language, LanguageError, LanguageFamily, LanguageRegistry,
    LanguageTag, Lexeme, LexemeMatch, Script, ScriptKind, Spelling, Valency, WritingSystem,
};

/// The languages and lexicon the parser can draw on.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub languages: Vec<Language>,
    pub lexicon: Vec<Lexeme>,
}

impl Catalog {
    /// A generation lexicon learned from annotated sentences: every lemma with
    /// the forms a treebank recorded for it, and the features they carried.
    ///
    /// This is how a realizer gets a lexicon for a language nobody wrote one
    /// for: a treebank already lists each word's lemma, form and features, so
    /// realizing its sentences needs nothing else. A form that is the lemma
    /// with no features is the headword and need not be listed.
    ///
    /// Each entry also counts how many times the lemma was seen, because a
    /// treebank is a corpus and counting it is free. That count is what lets a
    /// translator prefer the word people write over one that merely fits the
    /// definition: without it, every word that fits looks alike.
    pub fn learned(analyses: &[DependencyAnalysis], language: &LanguageTag) -> Self {
        let mut lexicon: std::collections::BTreeMap<(String, String), Lexeme> =
            std::collections::BTreeMap::new();
        for analysis in analyses {
            for (index, word) in analysis.words.iter().enumerate() {
                let Some(lemma) = &word.lemma else {
                    continue;
                };
                let entry = lexicon
                    .entry((lemma.clone(), word.upos.to_string()))
                    .or_insert_with(|| Lexeme {
                        headword: lemma.clone(),
                        language: language.clone(),
                        upos: Some(word.upos),
                        spellings: Vec::new(),
                        inflections: Vec::new(),
                        ..Lexeme::default()
                    });
                // Every sighting counts. A treebank is a corpus someone read
                // and annotated, so the numbers are what the language was
                // used like rather than a guess at it: a word that appears in
                // one sentence of a thousand is evidence for a rarer word than
                // one that appears in a hundred, and that is the evidence a
                // translator needs when several words fit.
                entry.frequency += 1;
                // A sentence's first capital is spelling, not morphology: a
                // lexicon records the word as it is written inside a sentence,
                // and the realizer puts the capital back when it needs one.
                let mut form = word.form.clone();
                if index == 0 && word.upos != uast_core::UPos::Propn {
                    form = uncapitalized(&form);
                }
                if form != *lemma || !word.features.is_empty() {
                    let inflection = Inflection {
                        form,
                        features: word.features.clone(),
                        dialect: None,
                    };
                    if !entry.inflections.iter().any(|seen| {
                        seen.form == inflection.form && seen.features == inflection.features
                    }) {
                        entry.inflections.push(inflection);
                    }
                }
            }
        }
        // What each verb governs, where the treebank shows it: a nominal object
        // settles transitivity, and a verb seen several times without any
        // nominal or clausal complement is taken to be intransitive. A verb
        // that takes `ccomp` (such as *wonder* or *say*) is never marked
        // intransitive from nominal-object counts alone.
        let mut governs: std::collections::BTreeMap<String, (usize, usize, usize)> =
            std::collections::BTreeMap::new();
        for analysis in analyses {
            for word in &analysis.words {
                if word.upos == uast_core::UPos::Verb
                    && let Some(lemma) = &word.lemma
                {
                    governs.entry(lemma.clone()).or_default().0 += 1;
                }
                if matches!(
                    word.relation.relation,
                    uast_core::UniversalRelation::Obj | uast_core::UniversalRelation::Ccomp
                ) && let Some(head) = word.head
                    && let Some(lemma) = analysis
                        .words
                        .get(head)
                        .and_then(|head| head.lemma.as_ref())
                {
                    let slot = governs.entry(lemma.clone()).or_default();
                    if word.relation.relation == uast_core::UniversalRelation::Obj {
                        slot.1 += 1;
                    } else {
                        slot.2 += 1;
                    }
                }
            }
        }
        for entry in lexicon.values_mut() {
            if entry.upos != Some(uast_core::UPos::Verb) {
                continue;
            }
            let (uses, objects, ccomps) =
                governs.get(&entry.headword).copied().unwrap_or((0, 0, 0));
            entry.valency = if objects > 0 {
                Valency::Transitive
            } else if uses >= 3 && ccomps == 0 {
                Valency::Intransitive
            } else {
                Valency::Unknown
            };
        }
        // Keep every word class for a lemma, ordering entries with the same
        // headword by descending observed frequency so a rare homograph class
        // does not shadow the dominant class during single-token lookup.
        let mut entries: Vec<Lexeme> = lexicon.into_values().collect();
        entries.sort_by(|a, b| {
            a.headword
                .cmp(&b.headword)
                .then_with(|| b.frequency.cmp(&a.frequency))
                .then_with(|| {
                    a.upos
                        .map(|u| u.to_string())
                        .cmp(&b.upos.map(|u| u.to_string()))
                })
        });
        Self {
            languages: Vec::new(),
            lexicon: entries,
        }
    }

    /// The same lexicon, with a record of each language its entries are in --
    /// at least the code and the family -- so that the catalog can name what
    /// it knows. A language whose family the record cannot settle is left
    /// unnamed rather than guessed at.
    ///
    /// This is what a seed needs as much as a learned lexicon does: a catalog
    /// of `es` words that carries no record of `es` cannot say that a Spanish
    /// sentence is Spanish, and `parse_detected_with` answers `und` for a
    /// sentence made entirely of its own lexicon.
    pub fn with_languages(mut self) -> Self {
        // A record names the base language, so `en-GB` and `en` name the same
        // language once -- and every narrower tag the lexicon uses is one of
        // that record's dialects, whichever comes first in the lexicon. The
        // test is by the base language, not by tag compatibility: `es` is
        // compatible with a catalog holding only `es-ES`, and such a catalog
        // still has no Spanish record with its dialects.
        for lexeme in &self.lexicon {
            let tag = &lexeme.language;
            if tag.is_undetermined() {
                continue;
            }
            let base = base_language(tag);
            // What this entry adds is the dialect it names, if it names one.
            let dialect = (tag != &base).then(|| Dialect {
                name: tag.as_str().to_string(),
                tag: tag.clone(),
            });
            // A language already recorded takes the dialect and nothing else:
            // building a second record would clone and discard what the first
            // already holds.
            if let Some(known) = self
                .languages
                .iter_mut()
                .find(|language| language.code == base)
            {
                if let Some(dialect) = dialect
                    && known.dialects.iter().all(|seen| seen.tag != dialect.tag)
                {
                    known.dialects.push(dialect);
                }
                continue;
            }
            let Some(mut record) = language_record(tag.as_str()) else {
                continue;
            };
            if let Some(dialect) = dialect
                && record.dialects.iter().all(|seen| seen.tag != dialect.tag)
            {
                record.dialects.push(dialect);
            }
            self.languages.push(record);
        }
        self
    }

    /// The catalog as JSON, the format `examples/build_lexicon` writes: a
    /// lexicon built once is a file, and this is the file's text.
    pub fn to_json(&self) -> Result<String, LanguageError> {
        serde_json::to_string(self)
            .map_err(|error| LanguageError::new(format!("the catalog cannot be written: {error}")))
    }

    /// A catalog read from JSON: what `examples/build_lexicon` wrote, opened by
    /// the crate that wrote it.
    ///
    /// ```no_run
    /// use uast_natural_language::Catalog;
    ///
    /// let text = std::fs::read_to_string("lexicon.json").expect("the file");
    /// let catalog = Catalog::from_json(&text).expect("a catalog");
    /// assert!(!catalog.lexicon.is_empty());
    /// ```
    pub fn from_json(text: &str) -> Result<Self, LanguageError> {
        serde_json::from_str(text)
            .map_err(|error| LanguageError::new(format!("the catalog cannot be read: {error}")))
    }

    /// The built-in catalog: several families and languages with their
    /// dialects and script inventories, plus a small lexicon of spelling and
    /// grammatical variants. Built once and shared across calls.
    pub fn builtin() -> &'static Self {
        static BUILTIN: OnceLock<Catalog> = OnceLock::new();

        BUILTIN.get_or_init(Self::build)
    }

    fn build() -> Self {
        let mut catalog = Self {
            languages: vec![
                Language {
                    name: "English".to_string(),
                    code: "en".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::IndoEuropean,
                    lineage: Vec::new(),
                    dialects: vec![
                        dialect("American English", "en-US"),
                        dialect("British English", "en-GB"),
                        dialect("Australian English", "en-AU"),
                    ],
                    scripts: vec![Script {
                        system: WritingSystem::Latin,
                        kind: ScriptKind::Alphabet,
                        characters: vec![
                            character("a", Some("a"), CharacterCategory::Letter, vec![]),
                            character("e", Some("e"), CharacterCategory::Letter, vec![]),
                        ],
                    }],
                },
                Language {
                    name: "Spanish".to_string(),
                    code: "es".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::IndoEuropean,
                    lineage: Vec::new(),
                    dialects: vec![
                        dialect("Peninsular Spanish", "es-ES"),
                        dialect("Mexican Spanish", "es-MX"),
                    ],
                    scripts: vec![Script {
                        system: WritingSystem::Latin,
                        kind: ScriptKind::Alphabet,
                        characters: vec![character(
                            "ñ",
                            Some("eñe"),
                            CharacterCategory::Letter,
                            vec![
                                component("n", ComponentRole::Base),
                                component("\u{0303}", ComponentRole::Diacritic),
                            ],
                        )],
                    }],
                },
                Language {
                    name: "Japanese".to_string(),
                    code: "ja".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::Japonic,
                    lineage: Vec::new(),
                    dialects: Vec::new(),
                    scripts: vec![
                        Script {
                            system: WritingSystem::Han,
                            kind: ScriptKind::Logosyllabary,
                            characters: vec![
                                character(
                                    "猫",
                                    Some("cat"),
                                    CharacterCategory::Logogram,
                                    vec![
                                        component("犭", ComponentRole::Radical),
                                        component("苗", ComponentRole::Base),
                                    ],
                                ),
                                character(
                                    "二",
                                    Some("two"),
                                    CharacterCategory::Logogram,
                                    vec![
                                        component("一", ComponentRole::Stroke),
                                        component("一", ComponentRole::Stroke),
                                    ],
                                ),
                            ],
                        },
                        Script {
                            system: WritingSystem::Hiragana,
                            kind: ScriptKind::Syllabary,
                            characters: vec![character(
                                "あ",
                                Some("a"),
                                CharacterCategory::Syllabogram,
                                vec![],
                            )],
                        },
                        Script {
                            system: WritingSystem::Katakana,
                            kind: ScriptKind::Syllabary,
                            characters: vec![character(
                                "ア",
                                Some("a"),
                                CharacterCategory::Syllabogram,
                                vec![],
                            )],
                        },
                    ],
                },
                Language {
                    name: "Mandarin Chinese".to_string(),
                    code: "zh".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::SinoTibetan,
                    lineage: Vec::new(),
                    dialects: vec![
                        dialect("Mainland Mandarin", "zh-CN"),
                        dialect("Taiwanese Mandarin", "zh-TW"),
                    ],
                    scripts: vec![Script {
                        system: WritingSystem::Han,
                        kind: ScriptKind::Logosyllabary,
                        characters: vec![
                            character("人", Some("person"), CharacterCategory::Logogram, vec![]),
                            character("大", Some("big"), CharacterCategory::Logogram, vec![]),
                            character(
                                "的",
                                Some("possessive"),
                                CharacterCategory::Logogram,
                                vec![],
                            ),
                            // Full-width punctuation lives in the same inventory
                            // as the ideographs: `Language::script` returns the
                            // first matching script, so a second Han entry would
                            // be unreachable.
                            character(
                                "。",
                                Some("full stop"),
                                CharacterCategory::Punctuation,
                                vec![],
                            ),
                        ],
                    }],
                },
                Language {
                    name: "Korean".to_string(),
                    code: "ko".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::Koreanic,
                    lineage: Vec::new(),
                    dialects: Vec::new(),
                    scripts: vec![Script {
                        system: WritingSystem::Hangul,
                        kind: ScriptKind::Alphabet,
                        characters: vec![character(
                            "한",
                            Some("han"),
                            CharacterCategory::Syllabogram,
                            vec![],
                        )],
                    }],
                },
                Language {
                    name: "Indonesian".to_string(),
                    code: "id".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::Austronesian,
                    lineage: Vec::new(),
                    dialects: Vec::new(),
                    scripts: Vec::new(),
                },
                Language {
                    name: "Swahili".to_string(),
                    code: "sw".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::NigerCongo,
                    lineage: Vec::new(),
                    dialects: Vec::new(),
                    scripts: Vec::new(),
                },
                Language {
                    name: "Arabic".to_string(),
                    code: "ar".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::AfroAsiatic,
                    lineage: Vec::new(),
                    dialects: Vec::new(),
                    scripts: vec![Script {
                        system: WritingSystem::Arabic,
                        kind: ScriptKind::Abjad,
                        characters: vec![character(
                            "ب",
                            Some("beh"),
                            CharacterCategory::Letter,
                            vec![],
                        )],
                    }],
                },
                Language {
                    name: "Russian".to_string(),
                    code: "ru".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::IndoEuropean,
                    lineage: Vec::new(),
                    dialects: Vec::new(),
                    scripts: vec![Script {
                        system: WritingSystem::Cyrillic,
                        kind: ScriptKind::Alphabet,
                        characters: vec![character(
                            "а",
                            Some("a"),
                            CharacterCategory::Letter,
                            vec![],
                        )],
                    }],
                },
                // The other languages written in Cyrillic. Each is named so
                // that the script is shared rather than Russian's alone: a
                // passage in Cyrillic is not Russian because Russian is the
                // only such language a catalog lists, and one that names four
                // of them has no evidence from the script alone.
                cyrillic("Ukrainian", "uk", LanguageFamily::IndoEuropean),
                cyrillic("Bulgarian", "bg", LanguageFamily::IndoEuropean),
                cyrillic("Serbian", "sr", LanguageFamily::IndoEuropean),
                cyrillic("Macedonian", "mk", LanguageFamily::IndoEuropean),
                cyrillic("Belarusian", "be", LanguageFamily::IndoEuropean),
                cyrillic("Kazakh", "kk", LanguageFamily::Turkic),
                cyrillic("Kyrgyz", "ky", LanguageFamily::Turkic),
                cyrillic("Mongolian", "mn", LanguageFamily::Unclassified),
            ],
            lexicon: vec![
                lexeme("color", "en", vec![spelling("colour", "en-GB")], vec![]),
                lexeme("center", "en", vec![spelling("centre", "en-GB")], vec![]),
                lexeme(
                    "organize",
                    "en",
                    vec![spelling("organise", "en-GB")],
                    vec![
                        inflection("organized", GrammaticalCategory::PastTense, None),
                        inflection("organised", GrammaticalCategory::PastTense, Some("en-GB")),
                    ],
                ),
                lexeme(
                    "aluminum",
                    "en",
                    vec![spelling("aluminium", "en-GB")],
                    vec![],
                ),
                lexeme(
                    "learn",
                    "en",
                    vec![],
                    vec![
                        inflection("learned", GrammaticalCategory::PastTense, None),
                        inflection("learnt", GrammaticalCategory::PastTense, Some("en-GB")),
                    ],
                ),
                lexeme(
                    "dream",
                    "en",
                    vec![],
                    vec![
                        inflection("dreamed", GrammaticalCategory::PastTense, None),
                        inflection("dreamt", GrammaticalCategory::PastTense, Some("en-GB")),
                    ],
                ),
                lexeme(
                    "get",
                    "en",
                    vec![],
                    vec![
                        inflection("got", GrammaticalCategory::PastTense, None),
                        inflection("gotten", GrammaticalCategory::PastParticiple, Some("en-US")),
                    ],
                ),
                lexeme("casa", "es", vec![], vec![]),
                lexeme("año", "es", vec![], vec![]),
                lexeme("rumah", "id", vec![], vec![]),
                lexeme("kitabu", "sw", vec![], vec![]),
                lexeme("كتاب", "ar", vec![], vec![]),
                lexeme("猫", "ja", vec![], vec![]),
            ],
        };
        for code in crate::LanguageProfile::languages() {
            if catalog.language(&code).is_none()
                && let Some(language) = known_language(&code)
            {
                catalog.languages.push(language);
            }
        }
        // Every language the statistical detector can identify needs a catalog
        // record, even when it has no built-in realization profile.
        for code in crate::natural_language_parser::DETECTOR_LANGUAGE_CODES {
            let code = code
                .parse::<LanguageTag>()
                .expect("a detector language tag");
            if catalog.language(&code).is_none()
                && let Some(language) = known_language(&code)
            {
                catalog.languages.push(language);
            }
        }
        catalog
    }

    /// Matches `word` against the lexicon as a headword, spelling, or
    /// inflected form.
    pub fn match_word(&self, word: &str) -> Option<LexemeMatch> {
        self.lexicon
            .iter()
            .find_map(|lexeme| lexeme.match_word(word))
    }

    /// The lexicon's words inside `token`, read as `language` writes them: a
    /// word the lexicon lists, followed only by particles and other entries
    /// the lexicon also lists.
    ///
    /// This is how a sentence in a language written without spaces between
    /// words is recognized from a lexicon: 富士山は is the entry 富士山 and the
    /// particle は, and neither of them is a token. The reading must end at the
    /// end of the token, so 山 inside 富士山 is not the entry 山 followed by an
    /// unknown 富士 -- a word is a word when what follows it is words too.
    ///
    /// Returns how many lexicon entries the token was read as, or `None` when
    /// it cannot be read that way.
    pub fn words_in(&self, token: &str, language: &LanguageTag) -> Option<usize> {
        let forms: Vec<&str> = self
            .lexicon
            .iter()
            .filter(|entry| entry.language == *language)
            .flat_map(|entry| {
                std::iter::once(entry.headword.as_str())
                    .chain(entry.inflections.iter().map(|form| form.form.as_str()))
                    .chain(
                        entry
                            .spellings
                            .iter()
                            .map(|spelling| spelling.form.as_str()),
                    )
            })
            .filter(|form| !form.is_empty())
            .collect();
        // The fewest entries the token can be read as, from its end: a word
        // that is longer is preferred, as Japanese words are.
        let mut best: Vec<Option<usize>> = vec![None; token.len() + 1];
        best[0] = Some(0);
        for at in 0..token.len() {
            let Some(count) = best[at] else {
                continue;
            };
            // A form is matched at a character boundary only: a byte inside a
            // character is not where a Japanese word starts.
            if !token.is_char_boundary(at) {
                continue;
            }
            for form in &forms {
                if token[at..].starts_with(form) {
                    let end = at + form.len();
                    if best[end].is_none_or(|seen| seen > count + 1) {
                        best[end] = Some(count + 1);
                    }
                }
            }
        }
        let count = best[token.len()]?;
        Some(count)
    }

    /// Finds the language recorded under `code`.
    pub fn language(&self, code: &LanguageTag) -> Option<&Language> {
        self.languages
            .iter()
            .find(|language| &language.code == code)
    }
}

/// A language written in the Cyrillic alphabet, with the script's first
/// letter as its one character. Named individually so that the script is
/// shared among several languages rather than claimed by one.
fn cyrillic(name: &str, tag: &str, family: LanguageFamily) -> Language {
    Language {
        name: name.to_string(),
        code: tag.parse::<LanguageTag>().expect("valid language tag"),
        family,
        lineage: Vec::new(),
        dialects: Vec::new(),
        scripts: vec![Script {
            system: WritingSystem::Cyrillic,
            kind: ScriptKind::Alphabet,
            characters: vec![character("а", Some("a"), CharacterCategory::Letter, vec![])],
        }],
    }
}

fn dialect(name: &str, tag: &str) -> Dialect {
    Dialect {
        name: name.to_string(),
        tag: tag
            .parse::<LanguageTag>()
            .expect("valid catalog language tag"),
    }
}

fn character(
    text: &str,
    name: Option<&str>,
    category: CharacterCategory,
    components: Vec<Component>,
) -> Character {
    Character {
        text: text.to_string(),
        name: name.map(|name| name.to_string()),
        category,
        components,
    }
}

fn component(text: &str, role: ComponentRole) -> Component {
    Component {
        text: text.to_string(),
        role,
    }
}

fn spelling(form: &str, dialect: &str) -> Spelling {
    Spelling {
        form: form.to_string(),
        dialect: Some(
            dialect
                .parse::<LanguageTag>()
                .expect("valid catalog language tag"),
        ),
    }
}

fn inflection(form: &str, category: GrammaticalCategory, dialect: Option<&str>) -> Inflection {
    Inflection::of(
        form,
        category,
        dialect.map(|tag| {
            tag.parse::<LanguageTag>()
                .expect("valid catalog language tag")
        }),
    )
}

fn lexeme(
    headword: &str,
    language: &str,
    spellings: Vec<Spelling>,
    inflections: Vec<Inflection>,
) -> Lexeme {
    Lexeme {
        headword: headword.to_string(),
        language: language
            .parse::<LanguageTag>()
            .expect("valid catalog language tag"),
        upos: None,
        spellings,
        inflections,
        ..Lexeme::default()
    }
}

/// `text` with its first letter in lower case, for a lexicon's citation form.
/// The record of the language `code` names, without scripts or dialects: the
/// family its lexicon's words belong to, and nothing claimed beyond it. It is
/// taken from the built-in catalog, which already records the families and
/// scripts of the languages this crate reads, so a seed and the built-in
/// catalog never disagree about a language.
pub(crate) fn language_record(code: &str) -> Option<Language> {
    let tag = code.parse::<LanguageTag>().ok()?;
    let base = base_language(&tag);
    let mut record = match Catalog::builtin().language(&base) {
        Some(record) => record.clone(),
        // A language the built-in catalog does not list, but whose family this
        // crate knows from its profiles or detector records; failing that, fall
        // back to the full IANA registry with `LanguageFamily::Unclassified`
        // rather than inventing a family.
        None => known_language(&base).or_else(|| {
            let entry = LanguageRegistry::lookup(base.as_str())?;
            Some(Language {
                name: entry.name.to_string(),
                code: base.clone(),
                family: LanguageFamily::Unclassified,
                lineage: Vec::new(),
                dialects: Vec::new(),
                scripts: Vec::new(),
            })
        })?,
    };
    record.code = base.clone();
    if tag != base && record.dialects.iter().all(|dialect| dialect.tag != tag) {
        record.dialects.push(Dialect {
            name: tag.as_str().to_string(),
            tag,
        });
    }
    // A seed's record is the family and the dialects, nothing invented: script
    // inventories belong to a catalog that means to classify characters, and a
    // seed is about words.
    record.scripts = Vec::new();
    Some(record)
}

/// The base language of `tag`: `es` for both `es` and `es-ES`.
///
/// A record names the base language, because a lexicon's words are Spanish
/// words whoever speaks them -- and a tag that is already the base adds no
/// dialect of its own: `es` is not a dialect of Spanish, it is Spanish.
fn base_language(tag: &LanguageTag) -> LanguageTag {
    tag.as_str()
        .split('-')
        .next()
        .unwrap_or_default()
        .parse::<LanguageTag>()
        .unwrap_or_else(|_| tag.clone())
}

/// A built-in detector record for a profile language or a detection-only
/// candidate, including the writing system needed to classify its script.
fn known_language(code: &LanguageTag) -> Option<Language> {
    let (name, family, system, kind, example) = match code.as_str() {
        "am" => (
            "Amharic",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Ethiopic,
            ScriptKind::Abugida,
            "ሀ",
        ),
        "bn" => (
            "Bengali",
            LanguageFamily::IndoEuropean,
            WritingSystem::Bengali,
            ScriptKind::Abugida,
            "অ",
        ),
        "de" => (
            "German",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ru" => (
            "Russian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "fr" => (
            "French",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gu" => (
            "Gujarati",
            LanguageFamily::IndoEuropean,
            WritingSystem::Gujarati,
            ScriptKind::Abugida,
            "અ",
        ),
        "he" => (
            "Hebrew",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Hebrew,
            ScriptKind::Abjad,
            "א",
        ),
        "it" => (
            "Italian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fa" => (
            "Persian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ب",
        ),
        "hi" => (
            "Hindi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "kn" => (
            "Kannada",
            LanguageFamily::Dravidian,
            WritingSystem::Kannada,
            ScriptKind::Abugida,
            "ಅ",
        ),
        "ml" => (
            "Malayalam",
            LanguageFamily::Dravidian,
            WritingSystem::Malayalam,
            ScriptKind::Abugida,
            "അ",
        ),
        "mr" => (
            "Marathi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "my" => (
            "Burmese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Myanmar,
            ScriptKind::Abugida,
            "က",
        ),
        "ne" => (
            "Nepali",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "pa" => (
            "Punjabi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Gurmukhi,
            ScriptKind::Abugida,
            "ਅ",
        ),
        "si" => (
            "Sinhala",
            LanguageFamily::IndoEuropean,
            WritingSystem::Sinhala,
            ScriptKind::Abugida,
            "අ",
        ),
        "ta" => (
            "Tamil",
            LanguageFamily::Dravidian,
            WritingSystem::Tamil,
            ScriptKind::Abugida,
            "அ",
        ),
        "te" => (
            "Telugu",
            LanguageFamily::Dravidian,
            WritingSystem::Telugu,
            ScriptKind::Abugida,
            "అ",
        ),
        "ur" => (
            "Urdu",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ب",
        ),
        "yi" => (
            "Yiddish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Hebrew,
            ScriptKind::Abjad,
            "א",
        ),
        _ => return detection_only_language(code),
    };
    Some(Language {
        name: name.to_string(),
        code: code.clone(),
        family,
        lineage: Vec::new(),
        dialects: Vec::new(),
        scripts: vec![writing_system(system, kind, example)],
    })
}

fn detection_only_language(code: &LanguageTag) -> Option<Language> {
    let (name, family, system, kind, example) = match code.as_str() {
        "eo" => (
            "Esperanto",
            LanguageFamily::Constructed,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pt" => (
            "Portuguese",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "uk" => (
            "Ukrainian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "ka" => (
            "Georgian",
            LanguageFamily::Family("kart1248".parse().ok()?),
            WritingSystem::Georgian,
            ScriptKind::Alphabet,
            "ა",
        ),
        "pl" => (
            "Polish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "jv" => (
            "Javanese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nb" => (
            "Norwegian Bokmål",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "da" => (
            "Danish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sv" => (
            "Swedish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fi" => (
            "Finnish",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tr" => (
            "Turkish",
            LanguageFamily::Turkic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nl" => (
            "Dutch",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hu" => (
            "Hungarian",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cs" => (
            "Czech",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "el" => (
            "Greek",
            LanguageFamily::IndoEuropean,
            WritingSystem::Greek,
            ScriptKind::Alphabet,
            "α",
        ),
        "bg" => (
            "Bulgarian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "be" => (
            "Belarusian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "ro" => (
            "Romanian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sl" => (
            "Slovenian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hr" => (
            "Croatian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sr" => (
            "Serbian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "mk" => (
            "Macedonian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "lt" => (
            "Lithuanian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lv" => (
            "Latvian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "et" => (
            "Estonian",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vi" => (
            "Vietnamese",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "th" => (
            "Thai",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Thai,
            ScriptKind::Abugida,
            "ก",
        ),
        "uz" => (
            "Uzbek",
            LanguageFamily::Turkic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "az" => (
            "Azerbaijani",
            LanguageFamily::Turkic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "or" => (
            "Odia",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Orya".parse().ok()?),
            ScriptKind::Abugida,
            "ଅ",
        ),
        "km" => (
            "Khmer",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Khmer,
            ScriptKind::Abugida,
            "ក",
        ),
        "lo" => (
            "Lao",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Lao,
            ScriptKind::Abugida,
            "ກ",
        ),
        "ha" => (
            "Hausa",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yo" => (
            "Yoruba",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ig" => (
            "Igbo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "so" => (
            "Somali",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mn" => (
            "Mongolian",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "ky" => (
            "Kyrgyz",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "tg" => (
            "Tajik",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "ps" => (
            "Pashto",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "ceb" => (
            "Cebuano",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tk" => (
            "Turkmen",
            LanguageFamily::Turkic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ak" => (
            "Akan",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "zu" => (
            "Zulu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sn" => (
            "Shona",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "su" => (
            "Sundanese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mg" => (
            "Malagasy",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mi" => (
            "Maori",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "qu" => (
            "Quechua",
            LanguageFamily::Family("quec1387".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gn" => (
            "Guarani",
            LanguageFamily::Family("tupi1275".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ht" => (
            "Haitian Creole",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rw" => (
            "Kinyarwanda",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ku" => (
            "Kurdish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tt" => (
            "Tatar",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "mt" => (
            "Maltese",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sm" => (
            "Samoan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "to" => (
            "Tongan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fj" => (
            "Fijian",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ny" => (
            "Chichewa",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ln" => (
            "Lingala",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "om" => (
            "Oromo",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "wo" => (
            "Wolof",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sc" => (
            "Sardinian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fy" => (
            "Western Frisian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fo" => (
            "Faroese",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "oc" => (
            "Occitan",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "br" => (
            "Breton",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ba" => (
            "Bashkir",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "cv" => (
            "Chuvash",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "lg" => (
            "Ganda",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kl" => (
            "Kalaallisut",
            LanguageFamily::Family("eski1264".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ay" => (
            "Aymara",
            LanguageFamily::Family("ayma1253".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gd" => (
            "Scottish Gaelic",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gl" => (
            "Galician",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "se" => (
            "Northern Sami",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kab" => (
            "Kabyle",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ki" => (
            "Kikuyu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ee" => (
            "Ewe",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sah" => (
            "Yakut",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "os" => (
            "Ossetian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "rm" => (
            "Romansh",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "co" => (
            "Corsican",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gv" => (
            "Manx",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kw" => (
            "Cornish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "chm" => (
            "Mari",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "udm" => (
            "Udmurt",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "kv" => (
            "Komi",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "bua" => (
            "Buryat",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "ff" => (
            "Fulah",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nah" => (
            "Nahuatl",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ast" => (
            "Asturian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hsb" => (
            "Upper Sorbian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tet" => (
            "Tetum",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bem" => (
            "Bemba",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tum" => (
            "Tumbuka",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ug" => (
            "Uyghur",
            LanguageFamily::Turkic,
            WritingSystem::Arabic,
            ScriptKind::Alphabet,
            "ا",
        ),
        "ce" => (
            "Chechen",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "ab" => (
            "Abkhaz",
            LanguageFamily::Family("abkh1242".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "tyv" => (
            "Tuvan",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "myv" => (
            "Erzya",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "an" => (
            "Aragonese",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "scn" => (
            "Sicilian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dsb" => (
            "Lower Sorbian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "csb" => (
            "Kashubian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "krl" => (
            "Karelian",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mdf" => (
            "Moksha",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "xal" => (
            "Kalmyk",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "alt" => (
            "Southern Altai",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "sg" => (
            "Sango",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "war" => (
            "Waray",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vec" => (
            "Venetian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "wa" => (
            "Walloon",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "szl" => (
            "Silesian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rue" => (
            "Rusyn",
            LanguageFamily::IndoEuropean,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "av" => (
            "Avar",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "lez" => (
            "Lezghian",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "inh" => (
            "Ingush",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "kaa" => (
            "Karakalpak",
            LanguageFamily::Turkic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gag" => (
            "Gagauz",
            LanguageFamily::Turkic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dv" => (
            "Dhivehi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Thaana,
            ScriptKind::Abjad,
            "އ",
        ),
        "iu" => (
            "Inuktitut",
            LanguageFamily::Family("eski1264".parse().ok()?),
            WritingSystem::CanadianAboriginal,
            ScriptKind::Syllabary,
            "ᐊ",
        ),
        "syr" => (
            "Syriac",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Syriac,
            ScriptKind::Abjad,
            "ܐ",
        ),
        "nap" => (
            "Neapolitan",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "srn" => (
            "Sranan Tongo",
            LanguageFamily::Creole,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kri" => (
            "Krio",
            LanguageFamily::Creole,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "min" => (
            "Minangkabau",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ace" => (
            "Achinese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ban" => (
            "Balinese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hil" => (
            "Hiligaynon",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pam" => (
            "Pampanga",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bo" => (
            "Tibetan",
            LanguageFamily::SinoTibetan,
            WritingSystem::Tibetan,
            ScriptKind::Abugida,
            "ཀ",
        ),
        "ilo" => (
            "Iloko",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bik" => (
            "Bikol",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pag" => (
            "Pangasinan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mad" => (
            "Madurese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fur" => (
            "Friulian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pms" => (
            "Piemontese",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lmo" => (
            "Lombard",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bm" => (
            "Bambara",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ts" => (
            "Tsonga",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sat" => (
            "Santali",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::OlChiki,
            ScriptKind::Alphabet,
            "ᱚ",
        ),
        "zgh" => (
            "Standard Moroccan Tamazight",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Tifinagh,
            ScriptKind::Alphabet,
            "ⴰ",
        ),
        "tn" => (
            "Tswana",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "st" => (
            "Southern Sotho",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ve" => (
            "Venda",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "efi" => (
            "Efik",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mos" => (
            "Mossi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fon" => (
            "Fon",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bug" => (
            "Buginese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lij" => (
            "Ligurian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nqo" => (
            "N'Ko",
            LanguageFamily::NigerCongo,
            WritingSystem::Nko,
            ScriptKind::Alphabet,
            "ߓ",
        ),
        "ii" => (
            "Sichuan Yi",
            LanguageFamily::SinoTibetan,
            WritingSystem::Yi,
            ScriptKind::Syllabary,
            "ꑳ",
        ),
        "dz" => (
            "Dzongkha",
            LanguageFamily::SinoTibetan,
            WritingSystem::Tibetan,
            ScriptKind::Abugida,
            "ཁ",
        ),
        "ext" => (
            "Extremaduran",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pap" => (
            "Papiamento",
            LanguageFamily::Creole,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "luo" => (
            "Luo",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "din" => (
            "Dinka",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kmb" => (
            "Kimbundu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "umb" => (
            "Umbundu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tiv" => (
            "Tiv",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cop" => (
            "Coptic",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Coptic,
            ScriptKind::Alphabet,
            "Ⲁ",
        ),
        "vai" => (
            "Vai",
            LanguageFamily::NigerCongo,
            WritingSystem::Vai,
            ScriptKind::Syllabary,
            "ꗬ",
        ),
        "arn" => (
            "Mapudungun",
            LanguageFamily::Family("arau1255".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nds" => (
            "Low German",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gsw" => (
            "Swiss German",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pcd" => (
            "Picard",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "frp" => (
            "Arpitan",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "krc" => (
            "Karachay-Balkar",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "kum" => (
            "Kumyk",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "nog" => (
            "Nogai",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "lis" => (
            "Lisu",
            LanguageFamily::SinoTibetan,
            WritingSystem::Lisu,
            ScriptKind::Alphabet,
            "ꓦ",
        ),
        "bax" => (
            "Bamun",
            LanguageFamily::NigerCongo,
            WritingSystem::Bamum,
            ScriptKind::Syllabary,
            "ꛕ",
        ),
        "dyu" => (
            "Dyula",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sus" => (
            "Susu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "snk" => (
            "Soninke",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vls" => (
            "West Flemish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "li" => (
            "Limburgish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ch" => (
            "Chamorro",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bbc" => (
            "Batak Toba",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bi" => (
            "Bislama",
            LanguageFamily::Creole,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "got" => (
            "Gothic",
            LanguageFamily::IndoEuropean,
            WritingSystem::Gothic,
            ScriptKind::Alphabet,
            "𐌰",
        ),
        "lep" => (
            "Lepcha",
            LanguageFamily::SinoTibetan,
            WritingSystem::Lepcha,
            ScriptKind::Abugida,
            "ᰀ",
        ),
        "sd" => (
            "Sindhi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "ks" => (
            "Kashmiri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "mai" => (
            "Maithili",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "bho" => (
            "Bhojpuri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "kok" => (
            "Konkani",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "new" => (
            "Newari",
            LanguageFamily::SinoTibetan,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "kha" => (
            "Khasi",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lus" => (
            "Lushai",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lif" => (
            "Limbu",
            LanguageFamily::SinoTibetan,
            WritingSystem::Limbu,
            ScriptKind::Abugida,
            "ᤁ",
        ),
        "tdd" => (
            "Tai Nüa",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::TaiLe,
            ScriptKind::Abugida,
            "ᥐ",
        ),
        "ty" => (
            "Tahitian",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ss" => (
            "Swati",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nd" => (
            "North Ndebele",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kg" => (
            "Kongo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kr" => (
            "Kanuri",
            LanguageFamily::Family("saha1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hz" => (
            "Herero",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mh" => (
            "Marshallese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "oj" => (
            "Ojibwa",
            LanguageFamily::Family("algi1248".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "blt" => (
            "Tai Dam",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::TaiViet,
            ScriptKind::Abugida,
            "ꪀ",
        ),
        "cjm" => (
            "Eastern Cham",
            LanguageFamily::Austronesian,
            WritingSystem::Cham,
            ScriptKind::Abugida,
            "ꨆ",
        ),
        "rn" => (
            "Rundi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lu" => (
            "Luba-Katanga",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ng" => (
            "Ndonga",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kj" => (
            "Kuanyama",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ik" => (
            "Inupiaq",
            LanguageFamily::Family("eski1264".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gil" => (
            "Gilbertese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ho" => (
            "Hiri Motu",
            LanguageFamily::Creole,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nr" => (
            "South Ndebele",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nod" => (
            "Northern Thai",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::TaiTham,
            ScriptKind::Abugida,
            "ᩉ",
        ),
        "mid" => (
            "Mandaic",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Mandaic,
            ScriptKind::Abjad,
            "ࡁ",
        ),
        "bal" => (
            "Baluchi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ل",
        ),
        "brh" => (
            "Brahui",
            LanguageFamily::Dravidian,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "zza" => (
            "Zaza",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ady" => (
            "Adyghe",
            LanguageFamily::Family("abkh1242".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "kjh" => (
            "Khakas",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "vep" => (
            "Veps",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "smn" => (
            "Inari Sami",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lzz" => (
            "Laz",
            LanguageFamily::Family("kart1248".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "smp" => (
            "Samaritan",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Samaritan,
            ScriptKind::Abjad,
            "ࠀ",
        ),
        "sjo" => (
            "Xibe",
            LanguageFamily::Family("tung1282".parse().ok()?),
            WritingSystem::Mongolian,
            ScriptKind::Alphabet,
            "ᠠ",
        ),
        "crh" => (
            "Crimean Tatar",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "cjs" => (
            "Shor",
            LanguageFamily::Turkic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "kca" => (
            "Khanty",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "mns" => (
            "Mansi",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "sma" => (
            "Southern Sami",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "smj" => (
            "Lule Sami",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sms" => (
            "Skolt Sami",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "liv" => (
            "Liv",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "phn" => (
            "Phoenician",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Phoenician,
            ScriptKind::Abjad,
            "𐤀",
        ),
        "otk" => (
            "Old Turkish",
            LanguageFamily::Turkic,
            WritingSystem::OldTurkic,
            ScriptKind::Alphabet,
            "𐰀",
        ),
        "izh" => (
            "Ingrian",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vot" => (
            "Votic",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "olo" => (
            "Livvi",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ket" => (
            "Ket",
            LanguageFamily::Family("yeni1252".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "esu" => (
            "Central Yupik",
            LanguageFamily::Family("eski1264".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ale" => (
            "Aleut",
            LanguageFamily::Family("eski1264".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ckt" => (
            "Chukot",
            LanguageFamily::Family("chuk1271".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "niv" => (
            "Gilyak",
            LanguageFamily::Family("nivk1234".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "non" => (
            "Old Norse",
            LanguageFamily::IndoEuropean,
            WritingSystem::Runic,
            ScriptKind::Alphabet,
            "ᚠ",
        ),
        "cu" => (
            "Church Slavic",
            LanguageFamily::IndoEuropean,
            WritingSystem::Glagolitic,
            ScriptKind::Alphabet,
            "ⰰ",
        ),
        "yrk" => (
            "Nenets",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "sel" => (
            "Selkup",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "evn" => (
            "Evenki",
            LanguageFamily::Family("tung1282".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "lud" => (
            "Ludian",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kpy" => (
            "Koryak",
            LanguageFamily::Family("chuk1271".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "jam" => (
            "Jamaican Creole English",
            LanguageFamily::Creole,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mfe" => (
            "Morisyen",
            LanguageFamily::Creole,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "crs" => (
            "Seselwa Creole French",
            LanguageFamily::Creole,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sga" => (
            "Old Irish (to 900)",
            LanguageFamily::IndoEuropean,
            WritingSystem::Ogham,
            ScriptKind::Alphabet,
            "ᚐ",
        ),
        "peo" => (
            "Old Persian (ca. 600-400 B.C.)",
            LanguageFamily::IndoEuropean,
            WritingSystem::OldPersian,
            ScriptKind::Syllabary,
            "𐎠",
        ),
        "nso" => (
            "Pedi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hmn" => (
            "Hmong",
            LanguageFamily::Family("hmon1336".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "guc" => (
            "Wayuu",
            LanguageFamily::Family("araw1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "shp" => (
            "Shipibo-Conibo",
            LanguageFamily::Family("pano1259".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mzn" => (
            "Mazanderani",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "glk" => (
            "Gilaki",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "nio" => (
            "Nganasan",
            LanguageFamily::Uralic,
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "eve" => (
            "Even",
            LanguageFamily::Family("tung1282".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "akk" => (
            "Akkadian",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Cuneiform,
            ScriptKind::Logosyllabary,
            "𒂍",
        ),
        "egy" => (
            "Ancient Egyptian",
            LanguageFamily::AfroAsiatic,
            WritingSystem::EgyptianHieroglyphs,
            ScriptKind::Logosyllabary,
            "𓉐",
        ),
        "sa" => (
            "Sanskrit",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "ang" => (
            "Old English",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yua" => (
            "Yucatec Maya",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lkt" => (
            "Lakota",
            LanguageFamily::Family("siou1252".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "iba" => (
            "Iban",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sco" => (
            "Scots",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dar" => (
            "Dargwa",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "xpr" => (
            "Parthian",
            LanguageFamily::IndoEuropean,
            WritingSystem::InscriptionalParthian,
            ScriptKind::Abjad,
            "𐭀",
        ),
        "xng" => (
            "Middle Mongolian",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::PhagsPa,
            ScriptKind::Abugida,
            "ꡀ",
        ),
        "sux" => (
            "Sumerian",
            LanguageFamily::Isolate,
            WritingSystem::Cuneiform,
            ScriptKind::Logosyllabary,
            "𒂍",
        ),
        "fro" => (
            "Old French",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "goh" => (
            "Old High German",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "quc" => (
            "K'iche'",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cho" => (
            "Choctaw",
            LanguageFamily::Family("musk1252".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mic" => (
            "Mi'kmaq",
            LanguageFamily::Family("algi1248".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lbe" => (
            "Lak",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "rup" => (
            "Aromanian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kaw" => (
            "Kawi",
            LanguageFamily::Austronesian,
            WritingSystem::Javanese,
            ScriptKind::Abugida,
            "ꦄ",
        ),
        "sas" => (
            "Sasak",
            LanguageFamily::Austronesian,
            WritingSystem::Balinese,
            ScriptKind::Abugida,
            "ᬅ",
        ),
        "mak" => (
            "Makasar",
            LanguageFamily::Austronesian,
            WritingSystem::Buginese,
            ScriptKind::Abugida,
            "ᨕ",
        ),
        "btx" => (
            "Batak Karo",
            LanguageFamily::Austronesian,
            WritingSystem::Batak,
            ScriptKind::Abugida,
            "ᯀ",
        ),
        "osn" => (
            "Old Sundanese",
            LanguageFamily::Austronesian,
            WritingSystem::Sundanese,
            ScriptKind::Abugida,
            "ᮃ",
        ),
        "mag" => (
            "Magahi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Kaithi,
            ScriptKind::Abugida,
            "𑂃",
        ),
        "omr" => (
            "Old Marathi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Modi,
            ScriptKind::Abugida,
            "𑘀",
        ),
        "chk" => (
            "Chuukese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lld" => (
            "Ladin",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tab" => (
            "Tabasaran",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Cyrillic,
            ScriptKind::Alphabet,
            "а",
        ),
        "ae" => (
            "Avestan",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Avst".parse().ok()?),
            ScriptKind::Alphabet,
            "𐬀",
        ),
        "arc" => (
            "Official Aramaic",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Other("Armi".parse().ok()?),
            ScriptKind::Abjad,
            "𐡀",
        ),
        "fuf" => (
            "Pular",
            LanguageFamily::NigerCongo,
            WritingSystem::Other("Adlm".parse().ok()?),
            ScriptKind::Alphabet,
            "𞤢",
        ),
        "osa" => (
            "Osage",
            LanguageFamily::Family("siou1252".parse().ok()?),
            WritingSystem::Other("Osge".parse().ok()?),
            ScriptKind::Alphabet,
            "𐓘",
        ),
        "mni" => (
            "Manipuri",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Mtei".parse().ok()?),
            ScriptKind::Abugida,
            "ꯑ",
        ),
        "bjn" => (
            "Banjar",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pon" => (
            "Pohnpeian",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pau" => (
            "Palauan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sid" => (
            "Sidamo",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nus" => (
            "Nuer",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rhg" => (
            "Rohingya",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Rohg".parse().ok()?),
            ScriptKind::Alphabet,
            "𐴀",
        ),
        "ccp" => (
            "Chakma",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Cakm".parse().ok()?),
            ScriptKind::Abugida,
            "𑄃",
        ),
        "mro" => (
            "Mru",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Mroo".parse().ok()?),
            ScriptKind::Alphabet,
            "𖩀",
        ),
        "uga" => (
            "Ugaritic",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Other("Ugar".parse().ok()?),
            ScriptKind::Abjad,
            "𐎀",
        ),
        "ett" => (
            "Etruscan",
            LanguageFamily::Unclassified,
            WritingSystem::Other("Ital".parse().ok()?),
            ScriptKind::Alphabet,
            "𐌀",
        ),
        "xsa" => (
            "Sabaean",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Other("Sarb".parse().ok()?),
            ScriptKind::Abjad,
            "𐩱",
        ),
        "srr" => (
            "Serer",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "wal" => (
            "Wolaytta",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kos" => (
            "Kosraean",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yap" => (
            "Yapese",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "srb" => (
            "Sora",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Other("Sora".parse().ok()?),
            ScriptKind::Alphabet,
            "𑃐",
        ),
        "bsq" => (
            "Bassa",
            LanguageFamily::NigerCongo,
            WritingSystem::Other("Bass".parse().ok()?),
            ScriptKind::Alphabet,
            "𖫐",
        ),
        "syl" => (
            "Sylheti",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Sylo".parse().ok()?),
            ScriptKind::Abugida,
            "ꠀ",
        ),
        "kyu" => (
            "Western Kayah",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Kali".parse().ok()?),
            ScriptKind::Alphabet,
            "ꤊ",
        ),
        "pal" => (
            "Pahlavi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Phli".parse().ok()?),
            ScriptKind::Abjad,
            "𐭠",
        ),
        "sog" => (
            "Sogdian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Sogd".parse().ok()?),
            ScriptKind::Abjad,
            "𐼰",
        ),
        "hoc" => (
            "Ho",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Other("Wara".parse().ok()?),
            ScriptKind::Alphabet,
            "𑢠",
        ),
        "men" => (
            "Mende",
            LanguageFamily::NigerCongo,
            WritingSystem::Other("Mend".parse().ok()?),
            ScriptKind::Syllabary,
            "𞠀",
        ),
        "xlc" => (
            "Lycian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Lyci".parse().ok()?),
            ScriptKind::Alphabet,
            "𐊀",
        ),
        "naq" => (
            "Khoekhoe",
            LanguageFamily::Family("khoe1240".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pi" => (
            "Pali",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Brah".parse().ok()?),
            ScriptKind::Abugida,
            "𑀅",
        ),
        "pgd" => (
            "Gandhari",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Khar".parse().ok()?),
            ScriptKind::Abugida,
            "𐨀",
        ),
        "saz" => (
            "Saurashtra",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Saur".parse().ok()?),
            ScriptKind::Abugida,
            "ꢂ",
        ),
        "dgo" => (
            "Dogri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Dogr".parse().ok()?),
            ScriptKind::Abugida,
            "𑠀",
        ),
        "esg" => (
            "Aheri Gondi",
            LanguageFamily::Dravidian,
            WritingSystem::Other("Gonm".parse().ok()?),
            ScriptKind::Abugida,
            "𑴀",
        ),
        "nnp" => (
            "Wancho Naga",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Wcho".parse().ok()?),
            ScriptKind::Alphabet,
            "𞋀",
        ),
        "txg" => (
            "Tangut",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Tang".parse().ok()?),
            ScriptKind::Logosyllabary,
            "𗀀",
        ),
        "bku" => (
            "Buhid",
            LanguageFamily::Austronesian,
            WritingSystem::Other("Buhd".parse().ok()?),
            ScriptKind::Abugida,
            "ᝀ",
        ),
        "hnn" => (
            "Hanunoo",
            LanguageFamily::Austronesian,
            WritingSystem::Other("Hano".parse().ok()?),
            ScriptKind::Abugida,
            "ᜠ",
        ),
        "tbw" => (
            "Tagbanwa",
            LanguageFamily::Austronesian,
            WritingSystem::Other("Tagb".parse().ok()?),
            ScriptKind::Abugida,
            "ᝠ",
        ),
        "xcr" => (
            "Carian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Cari".parse().ok()?),
            ScriptKind::Alphabet,
            "𐊠",
        ),
        "xld" => (
            "Lydian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Lydi".parse().ok()?),
            ScriptKind::Alphabet,
            "𐤠",
        ),
        "hlu" => (
            "Hieroglyphic Luwian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Hluw".parse().ok()?),
            ScriptKind::Logosyllabary,
            "𔐀",
        ),
        "xmr" => (
            "Meroitic",
            LanguageFamily::Unclassified,
            WritingSystem::Other("Merc".parse().ok()?),
            ScriptKind::Abugida,
            "𐦠",
        ),
        "xna" => (
            "Ancient North Arabian",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Other("Narb".parse().ok()?),
            ScriptKind::Abjad,
            "𐪀",
        ),
        "xmn" => (
            "Manichaean Middle Persian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Mani".parse().ok()?),
            ScriptKind::Abjad,
            "𐫀",
        ),
        "wsg" => (
            "Adilabad Gondi",
            LanguageFamily::Dravidian,
            WritingSystem::Other("Gong".parse().ok()?),
            ScriptKind::Abugida,
            "𑵠",
        ),
        "rej" => (
            "Rejang",
            LanguageFamily::Austronesian,
            WritingSystem::Other("Rjng".parse().ok()?),
            ScriptKind::Abugida,
            "ꤰ",
        ),
        "khb" => (
            "Lü",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Other("Talu".parse().ok()?),
            ScriptKind::Alphabet,
            "ᦀ",
        ),
        "aho" => (
            "Ahom",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Other("Ahom".parse().ok()?),
            ScriptKind::Abugida,
            "𑜀",
        ),
        "xco" => (
            "Chorasmian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Chrs".parse().ok()?),
            ScriptKind::Abjad,
            "𐾰",
        ),
        "xzh" => (
            "Zhang-Zhung",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Marc".parse().ok()?),
            ScriptKind::Abugida,
            "𑱲",
        ),
        "zkt" => (
            "Kitan",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Other("Kits".parse().ok()?),
            ScriptKind::Logosyllabary,
            "𘬀",
        ),
        "mww" => (
            "Hmong Daw",
            LanguageFamily::Family("hmon1336".parse().ok()?),
            WritingSystem::Other("Hmng".parse().ok()?),
            ScriptKind::Alphabet,
            "𖬀",
        ),
        "hnj" => (
            "Hmong Njua",
            LanguageFamily::Family("hmon1336".parse().ok()?),
            WritingSystem::Other("Hmnp".parse().ok()?),
            ScriptKind::Alphabet,
            "𞄀",
        ),
        "ctd" => (
            "Tedim Chin",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Pauc".parse().ok()?),
            ScriptKind::Alphabet,
            "𑫀",
        ),
        "hmd" => (
            "Large Flowery Miao",
            LanguageFamily::Family("hmon1336".parse().ok()?),
            WritingSystem::Other("Plrd".parse().ok()?),
            ScriptKind::Abugida,
            "𖼀",
        ),
        "oui" => (
            "Old Uighur",
            LanguageFamily::Turkic,
            WritingSystem::Other("Ougr".parse().ok()?),
            ScriptKind::Alphabet,
            "𐽰",
        ),
        "txo" => (
            "Toto",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Toto".parse().ok()?),
            ScriptKind::Alphabet,
            "𞊐",
        ),
        "nst" => (
            "Tase Naga",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Tnsa".parse().ok()?),
            ScriptKind::Alphabet,
            "𖩰",
        ),
        "udi" => (
            "Udi",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Other("Aghb".parse().ok()?),
            ScriptKind::Alphabet,
            "𐔰",
        ),
        "grc" => (
            "Ancient Greek",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Cprt".parse().ok()?),
            ScriptKind::Syllabary,
            "𐠀",
        ),
        "lab" => (
            "Linear A",
            LanguageFamily::Isolate,
            WritingSystem::Other("Lina".parse().ok()?),
            ScriptKind::Logosyllabary,
            "𐘀",
        ),
        "gmy" => (
            "Mycenaean Greek",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Linb".parse().ok()?),
            ScriptKind::Logosyllabary,
            "𐀀",
        ),
        "dmf" => (
            "Medefaidrin",
            LanguageFamily::Constructed,
            WritingSystem::Other("Medf".parse().ok()?),
            ScriptKind::Alphabet,
            "𖹠",
        ),
        "cmg" => (
            "Classical Mongolian",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Other("Soyo".parse().ok()?),
            ScriptKind::Abugida,
            "𑩜",
        ),
        "unr" => (
            "Mundari",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Other("Nagm".parse().ok()?),
            ScriptKind::Alphabet,
            "𞓐",
        ),
        "skr" => (
            "Saraiki",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Mult".parse().ok()?),
            ScriptKind::Abugida,
            "𑊀",
        ),
        "mjl" => (
            "Mandeali",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Takr".parse().ok()?),
            ScriptKind::Abugida,
            "𑚀",
        ),
        "kfr" => (
            "Kachhi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Khoj".parse().ok()?),
            ScriptKind::Abugida,
            "𑈀",
        ),
        "kmr" => (
            "Northern Kurdish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Yezi".parse().ok()?),
            ScriptKind::Alphabet,
            "𐺀",
        ),
        "nwc" => (
            "Classical Newari",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Newa".parse().ok()?),
            ScriptKind::Abugida,
            "𑐀",
        ),
        "als" => (
            "Tosk Albanian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Vith".parse().ok()?),
            ScriptKind::Alphabet,
            "𐖗",
        ),
        "hsn" => (
            "Xiang Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Nshu".parse().ok()?),
            ScriptKind::Syllabary,
            "𛅰",
        ),
        "khk" => (
            "Halh Mongolian",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Other("Zanb".parse().ok()?),
            ScriptKind::Abugida,
            "𑨀",
        ),
        "elx" => (
            "Elamite",
            LanguageFamily::Isolate,
            WritingSystem::Other("Elym".parse().ok()?),
            ScriptKind::Abjad,
            "𐿠",
        ),
        "mwr" => (
            "Marwari",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Mahj".parse().ok()?),
            ScriptKind::Abugida,
            "𑅐",
        ),
        "koi" => (
            "Komi-Permyak",
            LanguageFamily::Uralic,
            WritingSystem::Other("Perm".parse().ok()?),
            ScriptKind::Alphabet,
            "𐍐",
        ),
        "ohu" => (
            "Old Hungarian",
            LanguageFamily::Uralic,
            WritingSystem::Other("Hung".parse().ok()?),
            ScriptKind::Alphabet,
            "𐳀",
        ),
        "pmh" => (
            "Maharastri Prakrit",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Sidd".parse().ok()?),
            ScriptKind::Abugida,
            "𑖀",
        ),
        "psu" => (
            "Sauraseni Prakrit",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Bhks".parse().ok()?),
            ScriptKind::Abugida,
            "𑰀",
        ),
        "xnr" => (
            "Kangri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Shrd".parse().ok()?),
            ScriptKind::Abugida,
            "𑆃",
        ),
        "anp" => (
            "Angika",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Tirh".parse().ok()?),
            ScriptKind::Abugida,
            "𑒁",
        ),
        "syc" => (
            "Classical Syriac",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Other("Palm".parse().ok()?),
            ScriptKind::Abjad,
            "𐡠",
        ),
        "oar" => (
            "Old Aramaic",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Other("Nbat".parse().ok()?),
            ScriptKind::Abjad,
            "𐢀",
        ),
        "tmr" => (
            "Jewish Babylonian Aramaic",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Other("Hatr".parse().ok()?),
            ScriptKind::Abjad,
            "𐣠",
        ),
        "sbn" => (
            "Sindhi Bhil",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Sind".parse().ok()?),
            ScriptKind::Abugida,
            "𑊰",
        ),
        "ecy" => (
            "Eteocypriot",
            LanguageFamily::Isolate,
            WritingSystem::Other("Cpmn".parse().ok()?),
            ScriptKind::Syllabary,
            "𒾐",
        ),
        "aae" => (
            "Arbëreshë Albanian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Elba".parse().ok()?),
            ScriptKind::Alphabet,
            "𐔀",
        ),
        "tcy" => (
            "Tulu",
            LanguageFamily::Dravidian,
            WritingSystem::Other("Gran".parse().ok()?),
            ScriptKind::Abugida,
            "𑌅",
        ),
        "mdr" => (
            "Mandar",
            LanguageFamily::Austronesian,
            WritingSystem::Other("Maka".parse().ok()?),
            ScriptKind::Abugida,
            "𑻠",
        ),
        "omy" => (
            "Old Malay",
            LanguageFamily::Austronesian,
            WritingSystem::Other("Kawi".parse().ok()?),
            ScriptKind::Abugida,
            "𑼄",
        ),
        "xbc" => (
            "Bactrian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Phlp".parse().ok()?),
            ScriptKind::Abjad,
            "𐮀",
        ),
        "xme" => (
            "Median",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Sogo".parse().ok()?),
            ScriptKind::Abjad,
            "𐼀",
        ),
        "onw" => (
            "Old Nubian",
            LanguageFamily::Family("nubi1251".parse().ok()?),
            WritingSystem::Other("Mero".parse().ok()?),
            ScriptKind::Abugida,
            "𐦀",
        ),
        "lzh" => (
            "Literary Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Bopomofo,
            ScriptKind::Alphabet,
            "ㄅ",
        ),
        "ved" => (
            "Veddah",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Diak".parse().ok()?),
            ScriptKind::Abugida,
            "𑤀",
        ),
        "bfq" => (
            "Badaga",
            LanguageFamily::Dravidian,
            WritingSystem::Other("Nand".parse().ok()?),
            ScriptKind::Abugida,
            "𑦠",
        ),
        "enm" => (
            "Middle English",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Dsrt".parse().ok()?),
            ScriptKind::Alphabet,
            "𐐨",
        ),
        "yol" => (
            "Yola",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Shaw".parse().ok()?),
            ScriptKind::Alphabet,
            "𐑐",
        ),
        "aln" => (
            "Gheg Albanian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Todr".parse().ok()?),
            ScriptKind::Alphabet,
            "𐗀",
        ),
        "bap" => (
            "Bantawa",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Krai".parse().ok()?),
            ScriptKind::Abugida,
            "𖵃",
        ),
        "gvr" => (
            "Gurung",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Gukh".parse().ok()?),
            ScriptKind::Abugida,
            "𖄀",
        ),
        "suz" => (
            "Sunwar",
            LanguageFamily::SinoTibetan,
            WritingSystem::Other("Sunu".parse().ok()?),
            ScriptKind::Alphabet,
            "𑯀",
        ),
        "wof" => (
            "Gambian Wolof",
            LanguageFamily::NigerCongo,
            WritingSystem::Other("Gara".parse().ok()?),
            ScriptKind::Alphabet,
            "𐵰",
        ),
        "kfq" => (
            "Korku",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Other("Onao".parse().ok()?),
            ScriptKind::Alphabet,
            "𞗐",
        ),
        "kfa" => (
            "Kodava",
            LanguageFamily::Dravidian,
            WritingSystem::Other("Tutg".parse().ok()?),
            ScriptKind::Abugida,
            "𑎀",
        ),
        "frm" => (
            "Middle French",
            LanguageFamily::IndoEuropean,
            WritingSystem::Other("Dupl".parse().ok()?),
            ScriptKind::Alphabet,
            "𛰀",
        ),
        "fil" => (
            "Filipino",
            LanguageFamily::Austronesian,
            WritingSystem::Other("Tglg".parse().ok()?),
            ScriptKind::Abugida,
            "ᜀ",
        ),
        "xh" => (
            "Xhosa",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lb" => (
            "Luxembourgish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nn" => (
            "Norwegian Nynorsk",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tpi" => (
            "Tok Pisin",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ckb" => (
            "Central Kurdish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "awa" => (
            "Awadhi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "hne" => (
            "Chhattisgarhi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "bgc" => (
            "Haryanvi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "shn" => (
            "Shan",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Myanmar,
            ScriptKind::Abugida,
            "ၵ",
        ),
        "mnw" => (
            "Mon",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Myanmar,
            ScriptKind::Abugida,
            "က",
        ),
        "aa" => (
            "Afar",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yue" => (
            "Cantonese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nan" => (
            "Min Nan Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bar" => (
            "Bavarian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "luy" => (
            "Luyia",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kam" => (
            "Kamba",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nyn" => (
            "Nyankole",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ach" => (
            "Acoli",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kfy" => (
            "Kumaoni",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "gbm" => (
            "Garhwali",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "sdh" => (
            "Southern Kurdish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "wuu" => (
            "Wu Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hak" => (
            "Hakka Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tzm" => (
            "Central Atlas Tamazight",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "quz" => (
            "Cusco Quechua",
            LanguageFamily::Family("quec1387".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "frr" => (
            "Northern Frisian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ewo" => (
            "Ewondo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cgg" => (
            "Chiga",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mer" => (
            "Meru",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "teo" => (
            "Teso",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gcf" => (
            "Guadeloupean Creole French",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "shi" => (
            "Tachelhit",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rif" => (
            "Tarifit",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gan" => (
            "Gan Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cdo" => (
            "Min Dong Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cjy" => (
            "Jinyu Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mnp" => (
            "Min Bei Chinese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dhd" => (
            "Dhundari",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "mtr" => (
            "Mewari",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "bfy" => (
            "Bagheli",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "bns" => (
            "Bundeli",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "tw" => (
            "Twi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fuv" => (
            "Nigerian Fulfulde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bci" => (
            "Baoulé",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lua" => (
            "Luba-Lulua",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vmw" => (
            "Makhuwa",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yao" => (
            "Yao",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kln" => (
            "Kalenjin",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bgq" => (
            "Bagri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "mup" => (
            "Malvi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "bhb" => (
            "Bhili",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "bs" => (
            "Bosnian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pnb" => (
            "Western Punjabi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Arabic,
            ScriptKind::Abjad,
            "ا",
        ),
        "rwr" => (
            "Marwari",
            LanguageFamily::IndoEuropean,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "kru" => (
            "Kurukh",
            LanguageFamily::Dravidian,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "gon" => (
            "Gondi",
            LanguageFamily::Dravidian,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "dag" => (
            "Dagbani",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bin" => (
            "Edo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "xog" => (
            "Soga",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "loz" => (
            "Lozi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ksw" => (
            "S'gaw Karen",
            LanguageFamily::SinoTibetan,
            WritingSystem::Myanmar,
            ScriptKind::Abugida,
            "က",
        ),
        "toi" => (
            "Tonga",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nyo" => (
            "Nyoro",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mas" => (
            "Masai",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gaa" => (
            "Ga",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kac" => (
            "Kachin",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "brx" => (
            "Bodo",
            LanguageFamily::SinoTibetan,
            WritingSystem::Devanagari,
            ScriptKind::Abugida,
            "अ",
        ),
        "grt" => (
            "Garo",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "trp" => (
            "Kok Borok",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cnh" => (
            "Hakha Chin",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ndc" => (
            "Ndau",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nzi" => (
            "Nzima",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ttj" => (
            "Tooro",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "guz" => (
            "Gusii",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dav" => (
            "Taita",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gur" => (
            "Frafra",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kcg" => (
            "Tyap",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ann" => (
            "Obolo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pwo" => (
            "Pwo Western Karen",
            LanguageFamily::SinoTibetan,
            WritingSystem::Myanmar,
            ScriptKind::Abugida,
            "က",
        ),
        "ibb" => (
            "Ibibio",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kqn" => (
            "Kaonde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mdh" => (
            "Maguindanaon",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mrw" => (
            "Maranao",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tsg" => (
            "Tausug",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gor" => (
            "Gorontalo",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nia" => (
            "Nias",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tzo" => (
            "Tzotzil",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tzh" => (
            "Tzeltal",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mam" => (
            "Mam",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kek" => (
            "Kekchí",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cak" => (
            "Kaqchikel",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lhu" => (
            "Lahu",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ahk" => (
            "Akha",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "miq" => (
            "Miskito",
            LanguageFamily::Family("misu1242".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cni" => (
            "Asháninka",
            LanguageFamily::Family("araw1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "agr" => (
            "Aguaruna",
            LanguageFamily::Family("chac1251".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gym" => (
            "Ngäbere",
            LanguageFamily::Family("chib1249".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yrl" => (
            "Nheengatu",
            LanguageFamily::Family("tupi1275".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "quh" => (
            "South Bolivian Quechua",
            LanguageFamily::Family("quec1387".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ayr" => (
            "Central Aymara",
            LanguageFamily::Family("ayma1253".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gug" => (
            "Paraguayan Guaraní",
            LanguageFamily::Family("tupi1275".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "akl" => (
            "Aklanon",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kjb" => (
            "Q'anjob'al",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ixl" => (
            "Ixil",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "poh" => (
            "Poqomchi'",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "jac" => (
            "Popti'",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bew" => (
            "Betawi",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "quy" => (
            "Ayacucho Quechua",
            LanguageFamily::Family("quec1387".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "qvi" => (
            "Imbabura Highland Quichua",
            LanguageFamily::Family("quec1387".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bzd" => (
            "Bribri",
            LanguageFamily::Family("chib1249".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "jiv" => (
            "Shuar",
            LanguageFamily::Family("chac1251".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "zap" => (
            "Zapotec",
            LanguageFamily::Family("otom1299".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mix" => (
            "Mixtec",
            LanguageFamily::Family("otom1299".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ote" => (
            "Mezquital Otomi",
            LanguageFamily::Family("otom1299".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "maz" => (
            "Central Mazahua",
            LanguageFamily::Family("otom1299".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nhe" => (
            "Eastern Huasteca Nahuatl",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nhw" => (
            "Western Huasteca Nahuatl",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kwi" => (
            "Awa-Cuaiquer",
            LanguageFamily::Family("barb1265".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cof" => (
            "Tsafiki",
            LanguageFamily::Family("barb1265".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cbi" => (
            "Cha'palaa",
            LanguageFamily::Family("barb1265".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gnw" => (
            "Western Bolivian Guaraní",
            LanguageFamily::Family("tupi1275".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tvl" => (
            "Tuvaluan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "niu" => (
            "Niuean",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rar" => (
            "Rarotongan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "wls" => (
            "Wallisian",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fud" => (
            "East Futunan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hif" => (
            "Fiji Hindi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pis" => (
            "Pijin",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "meu" => (
            "Motu",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mcf" => (
            "Matsés",
            LanguageFamily::Family("pano1259".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cub" => (
            "Cubeo",
            LanguageFamily::Family("tuca1253".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "wbp" => (
            "Warlpiri",
            LanguageFamily::Family("pama1250".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pjt" => (
            "Pitjantjatjara",
            LanguageFamily::Family("pama1250".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "aer" => (
            "Eastern Arrernte",
            LanguageFamily::Family("pama1250".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tiw" => (
            "Tiwi",
            LanguageFamily::Isolate,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kjs" => (
            "East Kewa",
            LanguageFamily::Family("nucl1709".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "enq" => (
            "Enga",
            LanguageFamily::Family("nucl1709".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mel" => (
            "Central Melanau",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tue" => (
            "Tuyuca",
            LanguageFamily::Family("tuca1253".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sja" => (
            "Epena",
            LanguageFamily::Family("choc1280".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "des" => (
            "Desano",
            LanguageFamily::Family("tuca1253".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kue" => (
            "Kuman",
            LanguageFamily::Family("nucl1709".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gup" => (
            "Gunwinggu",
            LanguageFamily::Family("gunw1250".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mwp" => (
            "Kala Lagaw Ya",
            LanguageFamily::Family("pama1250".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "djr" => (
            "Djambarrpuyngu",
            LanguageFamily::Family("pama1250".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rop" => (
            "Kriol",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gcr" => (
            "Guianese Creole French",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "acf" => (
            "Saint Lucian Creole French",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ktu" => (
            "Kituba",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gvf" => (
            "Golin",
            LanguageFamily::Family("nucl1709".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "awb" => (
            "Awa",
            LanguageFamily::Family("nucl1709".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kpe" => (
            "Kpelle",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tem" => (
            "Temne",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dua" => (
            "Duala",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bas" => (
            "Basaa",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bum" => (
            "Bulu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fan" => (
            "Fang",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ebu" => (
            "Embu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ksb" => (
            "Shambala",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "seh" => (
            "Sena",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "zdj" => (
            "Ngazidja Comorian",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mgh" => (
            "Makhuwa-Meetto",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sbp" => (
            "Sangu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bez" => (
            "Bena",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "asa" => (
            "Asu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rof" => (
            "Rombo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "jmc" => (
            "Machame",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lag" => (
            "Langi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lgg" => (
            "Lugbara",
            LanguageFamily::Family("cent2225".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lun" => (
            "Lunda",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tuv" => (
            "Turkana",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "adh" => (
            "Adhola",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "alz" => (
            "Alur",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kdi" => (
            "Kumam",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lue" => (
            "Luvale",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yav" => (
            "Yangben",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bss" => (
            "Akoose",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bfd" => (
            "Bafut",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bkm" => (
            "Kom",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "swb" => (
            "Maore Comorian",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "wni" => (
            "Ndzwani Comorian",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "wlc" => (
            "Mwali Comorian",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "saq" => (
            "Samburu",
            LanguageFamily::Family("nilo1247".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vun" => (
            "Vunjo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rwk" => (
            "Rwa",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mgo" => (
            "Meta'",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "agq" => (
            "Aghem",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nnh" => (
            "Ngiemboon",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "jgo" => (
            "Ngomba",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ybb" => (
            "Yemba",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bbj" => (
            "Ghomálá'",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kjp" => (
            "Pwo Eastern Karen",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "blk" => (
            "Pa'o Karen",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rki" => (
            "Rakhine",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cfm" => (
            "Falam Chin",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tcz" => (
            "Thado Chin",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "njm" => (
            "Angami Naga",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "njo" => (
            "Ao Naga",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nsm" => (
            "Sumi Naga",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nmf" => (
            "Tangkhul Naga",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "njh" => (
            "Lotha Naga",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ljp" => (
            "Lampung Api",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mui" => (
            "Musi",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "btd" => (
            "Batak Dairi",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bts" => (
            "Batak Simalungun",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "btm" => (
            "Batak Mandailing",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sda" => (
            "Toraja-Sa'dan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "krj" => (
            "Kinaray-a",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "msb" => (
            "Masbatenyo",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sgd" => (
            "Surigaonon",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ami" => (
            "Amis",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bra" => (
            "Braj",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bjj" => (
            "Kanauji",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "wbr" => (
            "Wagdi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lmn" => (
            "Lambadi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sjp" => (
            "Surjapuri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rkt" => (
            "Rangpuri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ctg" => (
            "Chittagonian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gju" => (
            "Gujari",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hno" => (
            "Northern Hindko",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dty" => (
            "Dotyali",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kxu" => (
            "Kui",
            LanguageFamily::Dravidian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kxv" => (
            "Kuvi",
            LanguageFamily::Dravidian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mjt" => (
            "Sauria Paharia",
            LanguageFamily::Dravidian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yeu" => (
            "Yerukula",
            LanguageFamily::Dravidian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "khr" => (
            "Kharia",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mtq" => (
            "Muong",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kjg" => (
            "Khmu",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kdt" => (
            "Kuy",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bdq" => (
            "Bahnar",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pbv" => (
            "Pnar",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tts" => (
            "Northeastern Thai",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sou" => (
            "Southern Thai",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "za" => (
            "Zhuang",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pcc" => (
            "Bouyei",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kmc" => (
            "Southern Dong",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "swi" => (
            "Sui",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nut" => (
            "Nung",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tyz" => (
            "Tày",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lic" => (
            "Hlai",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "twh" => (
            "Tai Dón",
            LanguageFamily::Family("taik1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lrc" => (
            "Northern Luri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bqi" => (
            "Bakhtiari",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "luz" => (
            "Southern Luri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tly" => (
            "Talysh",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "haz" => (
            "Hazaragi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "qxq" => (
            "Qashqai",
            LanguageFamily::Turkic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "slr" => (
            "Salar",
            LanguageFamily::Turkic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sce" => (
            "Dongxiang",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mjg" => (
            "Tu",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dta" => (
            "Daur",
            LanguageFamily::Family("mong1329".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kbd" => (
            "Kabardian",
            LanguageFamily::Family("abkh1242".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rut" => (
            "Rutul",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tkr" => (
            "Tsakhur",
            LanguageFamily::Family("nakh1245".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vro" => (
            "Võro",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sjd" => (
            "Kildin Sami",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sje" => (
            "Pite Sami",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kpv" => (
            "Komi-Zyrian",
            LanguageFamily::Uralic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "itl" => (
            "Itelmen",
            LanguageFamily::Family("chuk1271".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gld" => (
            "Nanai",
            LanguageFamily::Family("tung1282".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ulc" => (
            "Ulch",
            LanguageFamily::Family("tung1282".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "taq" => (
            "Tamasheq",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "thv" => (
            "Tahaggart Tamahaq",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ttq" => (
            "Tawallammat Tamajaq",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "jbn" => (
            "Nafusi",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yaq" => (
            "Yaqui",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tar" => (
            "Central Tarahumara",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ood" => (
            "Tohono O'odham",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hop" => (
            "Hopi",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tzj" => (
            "Tz'utujil",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "apu" => (
            "Apurinã",
            LanguageFamily::Family("araw1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bba" => (
            "Baatonum",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kbp" => (
            "Kabiyè",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dga" => (
            "Southern Dagaare",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kss" => (
            "Southern Kisi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gba" => (
            "Gbaya",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sba" => (
            "Ngambay",
            LanguageFamily::Family("cent2225".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cpu" => (
            "Pichis Ashéninka",
            LanguageFamily::Family("araw1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pib" => (
            "Yine",
            LanguageFamily::Family("araw1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "com" => (
            "Comanche",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "shh" => (
            "Shoshoni",
            LanguageFamily::Family("utoa1244".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kpc" => (
            "Curripaco",
            LanguageFamily::Family("araw1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bwi" => (
            "Baniwa",
            LanguageFamily::Family("araw1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cot" => (
            "Caquinte",
            LanguageFamily::Family("araw1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kaq" => (
            "Capanahua",
            LanguageFamily::Family("pano1259".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cbr" => (
            "Cashibo-Cacataibo",
            LanguageFamily::Family("pano1259".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "guq" => (
            "Aché",
            LanguageFamily::Family("tupi1275".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "quv" => (
            "Sacapulteco",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mhc" => (
            "Mocho",
            LanguageFamily::Family("maya1287".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bqm" => (
            "Wumboko",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mxh" => (
            "Mvuba",
            LanguageFamily::Family("cent2225".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cko" => (
            "Anufo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kpo" => (
            "Ikposo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mbu" => (
            "Mbula-Bwazza",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ksf" => (
            "Bafia",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "baf" => (
            "Nubaca",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ngn" => (
            "Ngwo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nwe" => (
            "Ngwe",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "eko" => (
            "Koti",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nnb" => (
            "Nande",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nym" => (
            "Nyamwezi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pbb" => (
            "Páez",
            LanguageFamily::Isolate,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kbc" => (
            "Kadiwéu",
            LanguageFamily::Family("guai1249".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "xav" => (
            "Xavánte",
            LanguageFamily::Family("nucl1710".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bor" => (
            "Borôro",
            LanguageFamily::Family("boro1281".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cax" => (
            "Chiquitano",
            LanguageFamily::Family("chiq1248".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "suk" => (
            "Sukuma",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nyk" => (
            "Nyaneka",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kiz" => (
            "Kisi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sbs" => (
            "Subiya",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kde" => (
            "Makonde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mwn" => (
            "Nyamwanga",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nyy" => (
            "Nyakyusa-Ngonde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cjk" => (
            "Chokwe",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kng" => (
            "Koongo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yey" => (
            "Yeyi",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rim" => (
            "Nyaturu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gog" => (
            "Gogo",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cwe" => (
            "Kwere",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kdc" => (
            "Kutu",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vid" => (
            "Vidunda",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gay" => (
            "Gayo",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kvr" => (
            "Kerinci",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mkn" => (
            "Kupang Malay",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "abs" => (
            "Ambonese Malay",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "xmm" => (
            "Manado Malay",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nij" => (
            "Ngaju",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kxd" => (
            "Brunei Malay",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mhy" => (
            "Ma'anyan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tay" => (
            "Atayal",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pwn" => (
            "Paiwan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "trv" => (
            "Taroko",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pyu" => (
            "Puyuma",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bnn" => (
            "Bunun",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "szy" => (
            "Sakizaya",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tao" => (
            "Yami",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bcl" => (
            "Central Bikol",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mrn" => (
            "Cheke Holo",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ivb" => (
            "Ibatan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kqe" => (
            "Kalagan",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dob" => (
            "Dobu",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mjw" => (
            "Karbi",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "njz" => (
            "Nyishi",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "adi" => (
            "Adi",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "apt" => (
            "Apatani",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "taj" => (
            "Eastern Tamang",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tdg" => (
            "Western Tamang",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sip" => (
            "Sikkimese",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bft" => (
            "Balti",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "lbj" => (
            "Ladakhi",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tsj" => (
            "Tshangla",
            LanguageFamily::SinoTibetan,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bru" => (
            "Eastern Bru",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "brv" => (
            "Western Bru",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pac" => (
            "Pacoh",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sed" => (
            "Sedang",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "cma" => (
            "Maa",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kew" => (
            "West Kewa",
            LanguageFamily::Family("nucl1709".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "yss" => (
            "Yessan-Mayo",
            LanguageFamily::Family("sepi1257".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kpr" => (
            "Korafe-Yegha",
            LanguageFamily::Family("nucl1709".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "nco" => (
            "Sibe",
            LanguageFamily::Family("sout2948".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kcb" => (
            "Kawacha",
            LanguageFamily::Family("nucl1709".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sck" => (
            "Sadri",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hoj" => (
            "Hadothi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gbl" => (
            "Gamit",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "vas" => (
            "Vasavi",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dub" => (
            "Dubli",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bfz" => (
            "Mahasu Pahari",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kfc" => (
            "Konda-Dora",
            LanguageFamily::Dravidian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kfb" => (
            "Northwestern Kolami",
            LanguageFamily::Dravidian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pci" => (
            "Duruwa",
            LanguageFamily::Dravidian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "pcj" => (
            "Parenga",
            LanguageFamily::Family("aust1305".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fub" => (
            "Adamawa Fulfulde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ffm" => (
            "Maasina Fulfulde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fuc" => (
            "Pulaar",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fue" => (
            "Borgu Fulfulde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fuq" => (
            "Central-Eastern Niger Fulfulde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "fuh" => (
            "Western Niger Fulfulde",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "knc" => (
            "Central Kanuri",
            LanguageFamily::Family("saha1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kby" => (
            "Manga Kanuri",
            LanguageFamily::Family("saha1256".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bwr" => (
            "Bura-Pabir",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bol" => (
            "Bole",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ngi" => (
            "Ngizim",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "anc" => (
            "Ngas",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mfi" => (
            "Wandala",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "moz" => (
            "Mukulu",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "maf" => (
            "Mafa",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "xsm" => (
            "Kasem",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kus" => (
            "Kusaal",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bim" => (
            "Bimoba",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bud" => (
            "Ntcham",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bqc" => (
            "Boko",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "djm" => (
            "Jamsay Dogon",
            LanguageFamily::Family("dogo1299".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dts" => (
            "Toro So Dogon",
            LanguageFamily::Family("dogo1299".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mdd" => (
            "Mbum",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tui" => (
            "Tupuri",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "mua" => (
            "Mundang",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "krs" => (
            "Gbaya",
            LanguageFamily::Family("cent2225".parse().ok()?),
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gbg" => (
            "Gbanziri",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bjo" => (
            "Mid-Southern Banda",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "krw" => (
            "Western Krahn",
            LanguageFamily::NigerCongo,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bta" => (
            "Bata",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "rel" => (
            "Rendille",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "dsh" => (
            "Daasanach",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "bsw" => (
            "Baiso",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "kxc" => (
            "Konso",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gdl" => (
            "Dirasha",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ssy" => (
            "Saho",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "awn" => (
            "Awngi",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "byn" => (
            "Bilin",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gof" => (
            "Gofa",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "gmv" => (
            "Gamo",
            LanguageFamily::AfroAsiatic,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "af" => (
            "Afrikaans",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "la" => (
            "Latin",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sk" => (
            "Slovak",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "ca" => (
            "Catalan",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "tl" => (
            "Tagalog",
            LanguageFamily::Austronesian,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "hy" => (
            "Armenian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Armenian,
            ScriptKind::Alphabet,
            "ա",
        ),
        "cy" => (
            "Welsh",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        "sq" => (
            "Albanian",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "ë",
        ),
        "ga" => (
            "Irish",
            LanguageFamily::IndoEuropean,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "á",
        ),
        "eu" => (
            "Basque",
            LanguageFamily::Isolate,
            WritingSystem::Latin,
            ScriptKind::Alphabet,
            "a",
        ),
        _ => return None,
    };
    Some(Language {
        name: name.to_string(),
        code: code.clone(),
        family,
        lineage: Vec::new(),
        dialects: Vec::new(),
        scripts: vec![writing_system(system, kind, example)],
    })
}

fn writing_system(system: WritingSystem, kind: ScriptKind, example: &str) -> Script {
    Script {
        system,
        kind,
        characters: vec![character(
            example,
            Some(example),
            CharacterCategory::Letter,
            vec![],
        )],
    }
}

fn uncapitalized(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_lowercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::Catalog;
    use uast_core::{
        CharacterCategory, Component, ComponentRole, DependencyAnalysis, LanguageFamily,
        LanguageTag, ScriptKind, Valency, WritingSystem,
    };

    #[test]
    fn detection_only_languages_have_known_families() {
        let catalog = Catalog::builtin();
        for (code, family) in [
            ("ka", "kart1248"),
            ("vi", "aust1305"),
            ("th", "taik1256"),
            ("km", "aust1305"),
        ] {
            let language = catalog
                .language(&code.parse().expect("a language tag"))
                .expect("a detection record");
            assert_eq!(
                language.family,
                LanguageFamily::Family(family.parse().expect("a family glottocode")),
                "{code}"
            );
        }
    }

    #[test]
    fn a_learned_lexicon_knows_which_verbs_take_an_object() {
        let mut analyses = Vec::new();
        for _ in 0..3 {
            analyses.push(
                DependencyAnalysis::from_conllu(
                    "1\tI\tI\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
                     2\tsaw\tsee\tVERB\t_\tTense=Past\t0\troot\t_\t_\n\
                     3\thim\the\tPRON\t_\t_\t2\tobj\t_\t_\n",
                )
                .expect("a well-formed analysis"),
            );
            analyses.push(
                DependencyAnalysis::from_conllu(
                    "1\tI\tI\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
                     2\tsat\tsit\tVERB\t_\tTense=Past\t0\troot\t_\t_\n",
                )
                .expect("a well-formed analysis"),
            );
        }
        analyses.push(
            DependencyAnalysis::from_conllu(
                "1\tI\tI\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
                 2\tknow\tknow\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n",
            )
            .expect("a well-formed analysis"),
        );

        let catalog = Catalog::learned(&analyses, &"en".parse::<LanguageTag>().expect("a tag"));
        let valency = |headword: &str| {
            catalog
                .lexicon
                .iter()
                .find(|entry| entry.headword == headword)
                .map(|entry| entry.valency)
        };
        assert_eq!(
            valency("see"),
            Some(Valency::Transitive),
            "an object was seen"
        );
        assert_eq!(
            valency("sit"),
            Some(Valency::Intransitive),
            "three uses, no object"
        );
        assert_eq!(
            valency("know"),
            Some(Valency::Unknown),
            "one use says nothing"
        );
    }

    #[test]
    fn a_learned_lexicon_counts_how_often_each_word_was_seen() {
        // The same noun in three sentences and the verb in two: a count is what
        // the corpus says about which word a speaker reaches for, so it is taken
        // while the lexicon is built rather than guessed at afterwards.
        let mut analyses = Vec::new();
        for _ in 0..2 {
            analyses.push(
                DependencyAnalysis::from_conllu(
                    "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
                     2\thouse\thouse\tNOUN\t_\tNumber=Sing\t3\tnsubj\t_\t_\n\
                     3\tstands\tstand\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n",
                )
                .expect("a well-formed analysis"),
            );
        }
        analyses.push(
            DependencyAnalysis::from_conllu(
                "1\tA\ta\tDET\t_\t_\t2\tdet\t_\t_\n\
                 2\thouse\thouse\tNOUN\t_\tNumber=Sing\t3\tobj\t_\t_\n\
                 3\tfell\tfall\tVERB\t_\tTense=Past\t0\troot\t_\t_\n",
            )
            .expect("a well-formed analysis"),
        );

        let catalog = Catalog::learned(&analyses, &"en".parse::<LanguageTag>().expect("a tag"));
        let count = |headword: &str| {
            catalog
                .lexicon
                .iter()
                .find(|entry| entry.headword == headword)
                .map(|entry| entry.frequency)
        };
        assert_eq!(count("house"), Some(3));
        assert_eq!(count("stand"), Some(2));
        assert_eq!(count("fall"), Some(1));
        assert_eq!(count("the"), Some(2));
    }

    #[test]
    fn a_seed_lexicon_claims_no_frequency_it_did_not_count() {
        // A seed is a list of words someone chose, not a corpus: its entries say
        // `0`, which is "no evidence" and not a claim that the word is rare.
        for entry in &Catalog::builtin().lexicon {
            assert_eq!(entry.frequency, 0, "{} claims a count", entry.headword);
        }
    }

    #[test]
    fn a_lexicon_written_before_counts_existed_still_loads() {
        // An old file has no `frequency` on any entry; it must read as one whose
        // words have simply never been counted.
        let json = r#"{"languages":[],"lexicon":[{
            "headword":"casa","language":"es","spellings":[],"inflections":[]
        }]}"#;
        let catalog = Catalog::from_json(json).expect("an old catalog");
        assert_eq!(catalog.lexicon[0].headword, "casa");
        assert_eq!(catalog.lexicon[0].frequency, 0);
    }

    #[test]
    fn builtin_catalog_spans_families_and_dialects() {
        let catalog = Catalog::builtin();

        let english = catalog
            .language(&"en".parse::<LanguageTag>().expect("valid language tag"))
            .expect("expected English");
        assert_eq!(english.family, LanguageFamily::IndoEuropean);
        assert_eq!(english.dialects.len(), 3);

        let japanese = catalog
            .language(&"ja".parse::<LanguageTag>().expect("valid language tag"))
            .expect("expected Japanese");
        assert_eq!(japanese.family, LanguageFamily::Japonic);

        let german = catalog
            .language(&"de".parse::<LanguageTag>().expect("valid language tag"))
            .expect("expected the German detection profile");
        assert_eq!(german.family, LanguageFamily::IndoEuropean);
        assert!(german.script(&WritingSystem::Latin).is_some());

        assert!(catalog.match_word("colour").is_some());
        assert!(catalog.match_word("kitabu").is_some());
        assert!(catalog.match_word("الكتاب").is_none());
    }

    #[test]
    fn builtin_catalog_records_writing_systems() {
        let catalog = Catalog::builtin();

        let japanese = catalog
            .language(&"ja".parse::<LanguageTag>().expect("valid language tag"))
            .expect("expected Japanese");

        let han = japanese.script(&WritingSystem::Han).expect("expected Han");
        assert_eq!(han.kind, ScriptKind::Logosyllabary);
        let two = han.character("二").expect("expected 二");
        assert_eq!(two.category, CharacterCategory::Logogram);
        assert_eq!(
            two.components,
            vec![
                Component {
                    text: "一".to_string(),
                    role: ComponentRole::Stroke,
                },
                Component {
                    text: "一".to_string(),
                    role: ComponentRole::Stroke,
                },
            ]
        );

        let hiragana = japanese
            .script(&WritingSystem::Hiragana)
            .expect("expected Hiragana");
        assert_eq!(hiragana.kind, ScriptKind::Syllabary);
        assert_eq!(
            hiragana
                .character("あ")
                .map(|character| &character.category),
            Some(&CharacterCategory::Syllabogram)
        );

        let spanish = catalog
            .language(&"es".parse::<LanguageTag>().expect("valid language tag"))
            .expect("expected Spanish");
        let latin = spanish
            .script(&WritingSystem::Latin)
            .expect("expected Latin");
        let enye = latin.character("ñ").expect("expected ñ");
        assert_eq!(
            enye.components,
            vec![
                Component {
                    text: "n".to_string(),
                    role: ComponentRole::Base,
                },
                Component {
                    text: "\u{0303}".to_string(),
                    role: ComponentRole::Diacritic,
                },
            ]
        );
    }

    #[test]
    fn with_languages_names_any_registered_human_language_from_the_iana_registry() {
        for (code, expected_name) in [
            ("nv", "Navajo"),
            ("tok", "Toki Pona"),
            ("chr", "Cherokee"),
            ("haw", "Hawaiian"),
        ] {
            let tag: LanguageTag = code.parse().expect("valid tag");
            let catalog = Catalog {
                languages: Vec::new(),
                lexicon: vec![uast_core::Lexeme {
                    headword: "sample".to_string(),
                    language: tag.clone(),
                    ..uast_core::Lexeme::default()
                }],
            }
            .with_languages();
            let language = catalog.language(&tag).expect("registered language");
            assert_eq!(language.name, expected_name);
            assert_eq!(language.family, LanguageFamily::Unclassified);
        }
    }

    #[test]
    fn catalogs_roundtrip_through_serde() {
        let catalog = Catalog::builtin();

        let json = serde_json::to_string(&catalog).expect("expected serialization");
        let decoded: Catalog = serde_json::from_str(&json).expect("expected deserialization");

        assert_eq!(decoded, *catalog);
    }
}
