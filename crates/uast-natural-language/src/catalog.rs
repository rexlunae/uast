use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use uast_core::{
    Character, CharacterCategory, Component, ComponentRole, DependencyAnalysis, Dialect,
    GrammaticalCategory, Inflection, Language, LanguageFamily, LanguageTag, Lexeme, LexemeMatch,
    Script, ScriptKind, Spelling, WritingSystem,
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
    pub fn learned(analyses: &[DependencyAnalysis], language: &LanguageTag) -> Self {
        let mut lexicon: std::collections::BTreeMap<String, Lexeme> =
            std::collections::BTreeMap::new();
        for analysis in analyses {
            for (index, word) in analysis.words.iter().enumerate() {
                let Some(lemma) = &word.lemma else {
                    continue;
                };
                let entry = lexicon.entry(lemma.clone()).or_insert_with(|| Lexeme {
                    headword: lemma.clone(),
                    language: language.clone(),
                    upos: Some(word.upos),
                    spellings: Vec::new(),
                    inflections: Vec::new(),
                });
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
        Self {
            languages: Vec::new(),
            lexicon: lexicon.into_values().collect(),
        }
    }

    /// The built-in catalog: several families and languages with their
    /// dialects and script inventories, plus a small lexicon of spelling and
    /// grammatical variants. Built once and shared across calls.
    pub fn builtin() -> &'static Self {
        static BUILTIN: OnceLock<Catalog> = OnceLock::new();

        BUILTIN.get_or_init(Self::build)
    }

    fn build() -> Self {
        Self {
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
        }
    }

    /// Matches `word` against the lexicon as a headword, spelling, or
    /// inflected form.
    pub fn match_word(&self, word: &str) -> Option<LexemeMatch> {
        self.lexicon
            .iter()
            .find_map(|lexeme| lexeme.match_word(word))
    }

    /// Finds the language recorded under `code`.
    pub fn language(&self, code: &LanguageTag) -> Option<&Language> {
        self.languages
            .iter()
            .find(|language| &language.code == code)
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
    }
}

/// `text` with its first letter in lower case, for a lexicon's citation form.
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
        CharacterCategory, Component, ComponentRole, LanguageFamily, LanguageTag, ScriptKind,
        WritingSystem,
    };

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
    fn catalogs_roundtrip_through_serde() {
        let catalog = Catalog::builtin();

        let json = serde_json::to_string(&catalog).expect("expected serialization");
        let decoded: Catalog = serde_json::from_str(&json).expect("expected deserialization");

        assert_eq!(decoded, *catalog);
    }
}
