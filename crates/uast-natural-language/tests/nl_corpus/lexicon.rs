//! A small lexicon per supported language, written for this corpus.
// The lexicons are one set shared by a language's round-trip file and the
// tests that name its corners, so one a file does not use is not dead.
#![allow(dead_code)]

//!
//! A seed ships the words of one documentation sentence. The corpus is about
//! the corners of each language, so reading it *and writing it back* needs a
//! lexicon that holds the corner: the sentence's words, the forms a paradigm
//! gives them, and the particles or clitics that make one language's round trip
//! differ from another's. Each lexicon here is written for this repository and
//! so under its licence, like the seeds are.
//!
//! What each lexicon is for is its language's round-trip file: `corpus_round_trip`
//! reads a sentence with the profile and the lexicon, writes it back, and asks
//! that the text be the one it started from. A word missing from a lexicon is a
//! word the reader refuses by name, so a lexicon that is too small shows up as a
//! refusal and not as a wrong sentence.

use uast_core::{Inflection, Lexeme, UPos, Valency};
use uast_natural_language::Catalog;

/// One entry: a headword with the forms that realize it, and what it governs.
fn entry(
    language: &str,
    upos: UPos,
    headword: &str,
    forms: &[(&str, &[&str])],
    valency: Valency,
) -> Lexeme {
    Lexeme {
        headword: headword.to_string(),
        language: language.parse().expect("a language tag"),
        upos: Some(upos),
        frequency: 0,
        spellings: Vec::new(),
        inflections: forms
            .iter()
            .map(|(form, features)| Inflection {
                form: form.to_string(),
                features: features
                    .iter()
                    .map(|feature| feature.parse().expect("a UD feature"))
                    .collect(),
                dialect: None,
            })
            .collect(),
        valency,
        concepts: Vec::new(),
    }
}

/// An entry that governs nothing.
fn word(language: &str, upos: UPos, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
    entry(language, upos, headword, forms, Valency::Unknown)
}

/// A verb that takes an object.
fn transitive(language: &str, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
    entry(language, UPos::Verb, headword, forms, Valency::Transitive)
}

/// A verb that takes none.
fn intransitive(language: &str, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
    entry(language, UPos::Verb, headword, forms, Valency::Intransitive)
}

/// The lexicon a language's corpus is read and written with.
pub fn lexicon(code: &str) -> Catalog {
    let mut catalog = match code {
        "ar" => arabic(),
        "de" => german(),
        "en" => english(),
        "es" => spanish(),
        "id" => indonesian(),
        "ja" => japanese(),
        "ko" => korean(),
        "sw" => swahili(),
        "zh" => chinese(),
        other => panic!("{other} is a supported language with no corpus lexicon"),
    };
    // The record of each language the words are in, so a catalog can name what
    // it holds.
    catalog = catalog.with_languages();
    catalog
}

/// English: a determiner, a noun with its plural, an adjective, a copula, a
/// transitive verb and an intransitive one.
fn english() -> Catalog {
    let en = "en";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            word(
                en,
                UPos::Det,
                "the",
                &[("the", &["Number=Sing"]), ("the", &["Number=Plur"])],
            ),
            word(
                en,
                UPos::Noun,
                "cat",
                &[("cat", &["Number=Sing"]), ("cats", &["Number=Plur"])],
            ),
            word(
                en,
                UPos::Noun,
                "mat",
                &[("mat", &["Number=Sing"]), ("mats", &["Number=Plur"])],
            ),
            word(
                en,
                UPos::Adj,
                "big",
                &[("big", &["Number=Sing"]), ("big", &["Number=Plur"])],
            ),
            word(
                en,
                UPos::Aux,
                "be",
                &[
                    ("is", &["Number=Sing", "Person=3", "Tense=Pres"]),
                    ("are", &["Number=Plur", "Person=3", "Tense=Pres"]),
                ],
            ),
            intransitive(en, "sit", &[("sat", &["Tense=Past"])]),
            transitive(en, "see", &[("saw", &["Tense=Past"])]),
            word(en, UPos::Adp, "on", &[("on", &[])]),
        ],
    }
}

/// Spanish: agreement both ways, a clitic before a finite verb, and a noun
/// whose plural is irregular.
fn spanish() -> Catalog {
    let es = "es";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            word(
                es,
                UPos::Det,
                "el",
                &[
                    ("el", &["Gender=Masc", "Number=Sing"]),
                    ("la", &["Gender=Fem", "Number=Sing"]),
                    ("los", &["Gender=Masc", "Number=Plur"]),
                    ("las", &["Gender=Fem", "Number=Plur"]),
                ],
            ),
            word(
                es,
                UPos::Noun,
                "casa",
                &[
                    ("casa", &["Gender=Fem", "Number=Sing"]),
                    ("casas", &["Gender=Fem", "Number=Plur"]),
                ],
            ),
            word(
                es,
                UPos::Noun,
                "niño",
                &[
                    ("niño", &["Gender=Masc", "Number=Sing"]),
                    ("niños", &["Gender=Masc", "Number=Plur"]),
                ],
            ),
            word(
                es,
                UPos::Noun,
                "gato",
                &[
                    ("gato", &["Gender=Masc", "Number=Sing"]),
                    ("gatos", &["Gender=Masc", "Number=Plur"]),
                ],
            ),
            word(
                es,
                UPos::Adj,
                "grande",
                &[
                    ("grande", &["Gender=Fem", "Number=Sing"]),
                    ("grande", &["Gender=Masc", "Number=Sing"]),
                    ("grandes", &["Number=Plur"]),
                ],
            ),
            word(
                es,
                UPos::Aux,
                "ser",
                &[
                    ("es", &["Number=Sing", "Person=3", "Tense=Pres"]),
                    ("son", &["Number=Plur", "Person=3", "Tense=Pres"]),
                ],
            ),
            intransitive(
                es,
                "jugar",
                &[("juega", &["Number=Sing", "Person=3", "Tense=Pres"])],
            ),
            transitive(
                es,
                "ver",
                &[("ve", &["Number=Sing", "Person=3", "Tense=Pres"])],
            ),
        ],
    }
}

/// German: three genders, four cases, a determiner that takes its case from
/// the relation, and a verb in second position.
fn german() -> Catalog {
    let de = "de";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            word(
                de,
                UPos::Det,
                "der",
                &[
                    ("der", &["Gender=Masc", "Number=Sing", "Case=Nom"]),
                    ("den", &["Gender=Masc", "Number=Sing", "Case=Acc"]),
                ],
            ),
            word(
                de,
                UPos::Noun,
                "Hund",
                &[("Hund", &["Gender=Masc", "Number=Sing"])],
            ),
            word(
                de,
                UPos::Noun,
                "Mann",
                &[("Mann", &["Gender=Masc", "Number=Sing"])],
            ),
            transitive(
                de,
                "sehen",
                &[("sieht", &["Number=Sing", "Person=3", "Tense=Pres"])],
            ),
            intransitive(
                de,
                "laufen",
                &[("läuft", &["Number=Sing", "Person=3", "Tense=Pres"])],
            ),
        ],
    }
}

/// Japanese: the particles that mark a phrase, and a copula that writes
/// である as で and ある.
fn japanese() -> Catalog {
    let ja = "ja";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            word(ja, UPos::Propn, "富士山", &[("富士山", &[])]),
            word(ja, UPos::Propn, "日本", &[("日本", &[])]),
            word(ja, UPos::Noun, "活火山", &[("活火山", &[])]),
            word(ja, UPos::Noun, "山体", &[("山体", &[])]),
            word(ja, UPos::Noun, "山", &[("山", &[])]),
            word(ja, UPos::Noun, "体", &[("体", &[])]),
            word(ja, UPos::Noun, "家", &[("家", &[])]),
            word(ja, UPos::Noun, "猫", &[("猫", &[])]),
            word(ja, UPos::Adj, "大きい", &[("大きい", &[])]),
            word(ja, UPos::Pron, "私", &[("私", &[])]),
            word(
                ja,
                UPos::Verb,
                "だ",
                &[
                    ("だ", &["Tense=Pres"]),
                    ("で", &["Tense=Pres", "VerbForm=Ger"]),
                ],
            ),
            word(ja, UPos::Aux, "ある", &[("ある", &["Tense=Pres"])]),
            intransitive(ja, "ある", &[("ある", &["Tense=Pres"])]),
            word(ja, UPos::Adp, "は", &[("は", &["Prominence=Top"])]),
            word(ja, UPos::Adp, "が", &[("が", &["Case=Nom"])]),
            word(ja, UPos::Adp, "を", &[("を", &["Case=Acc"])]),
            word(ja, UPos::Adp, "に", &[("に", &["Case=Dat"])]),
            word(ja, UPos::Adp, "の", &[("の", &["Case=Gen"])]),
        ],
    }
}

/// Chinese: no inflection at all, and a clause whose roles come from where its
/// words stand.
fn chinese() -> Catalog {
    let zh = "zh";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            word(zh, UPos::Pron, "我", &[("我", &[])]),
            transitive(zh, "喜欢", &[("喜欢", &[])]),
            transitive(zh, "吃", &[("吃", &[])]),
            word(zh, UPos::Noun, "猫", &[("猫", &[])]),
            word(zh, UPos::Noun, "房子", &[("房子", &[])]),
            word(zh, UPos::Adj, "大", &[("大", &[])]),
            transitive(zh, "看", &[("看", &[])]),
            word(zh, UPos::Det, "这", &[("这", &["PronType=Dem"])]),
        ],
    }
}

/// Korean: a verb-final clause whose particles are words of their own.
fn korean() -> Catalog {
    let ko = "ko";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            word(ko, UPos::Noun, "아이", &[("아이", &[])]),
            word(ko, UPos::Noun, "책", &[("책", &[])]),
            word(ko, UPos::Pron, "나", &[("나는", &[])]),
            word(ko, UPos::Adp, "가", &[("가", &[])]),
            word(ko, UPos::Adp, "을", &[("을", &[])]),
            transitive(ko, "읽다", &[("읽는다", &["Tense=Pres"])]),
        ],
    }
}

/// Indonesian: no inflection, and a demonstrative written after its noun.
fn indonesian() -> Catalog {
    let id = "id";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            word(id, UPos::Noun, "kucing", &[("kucing", &[])]),
            word(id, UPos::Det, "itu", &[("itu", &["PronType=Dem"])]),
            intransitive(id, "tidur", &[("tidur", &[])]),
            word(id, UPos::Noun, "rumah", &[("rumah", &[])]),
            word(id, UPos::Adj, "besar", &[("besar", &[])]),
        ],
    }
}

/// Swahili: one word for every subject and tense, written as Swahili writes
/// it, and a clause whose subject may be left out.
fn swahili() -> Catalog {
    let sw = "sw";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            word(sw, UPos::Pron, "Mimi", &[("Mimi", &[])]),
            transitive(sw, "ninasoma", &[("ninasoma", &["Tense=Pres"])]),
            word(sw, UPos::Noun, "kitabu", &[("kitabu", &[])]),
        ],
    }
}

/// Arabic: a verb-initial clause, and the article written against its noun.
fn arabic() -> Catalog {
    let ar = "ar";
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            transitive(ar, "يقرأ", &[("يقرأ", &[])]),
            word(ar, UPos::Noun, "الطفل", &[("الطفل", &[])]),
            word(ar, UPos::Noun, "الكتاب", &[("الكتاب", &[])]),
        ],
    }
}
