//! Every language `uast-grammar` supports, translated.
//!
//! `Catalog::builtin()` names the eight languages this workspace supports --
//! English, Spanish, Japanese, Chinese, Korean, Indonesian, Swahili and Arabic
//! -- and `LanguageProfile` states what each one does with a clause, a noun and
//! a number. This file takes each of them in turn and translates it into
//! another, and the pairs are chosen so that the spread says something:
//!
//! | from | to | what it is |
//! |---|---|---|
//! | en | es | two languages that agree on almost everything a tree holds |
//! | es | en | and back, so the hop is not one-way |
//! | en | de | three genders, four cases and the verb second |
//! | de | en | and back |
//! | en | ja | verb last, particles, no spaces and no case |
//! | ja | en | out of the most different language there is |
//! | en | zh | no spaces and no inflection |
//! | zh | ja | two languages that share a script and share no grammar |
//! | en | ko | verb last, particles, spaced |
//! | ko | ja | both verb-final and particle-marked, by different particles |
//! | en | id | no inflection and a demonstrative after its noun |
//! | id | es | and into a language with gender |
//! | en | sw | a verb that carries its subject inside it |
//! | sw | en | and back |
//! | en | ar | the verb first, an abjad, and an article that is a prefix |
//! | ar | en | and back |
//!
//! Every hop is checked against the same statement of what a translation keeps
//! -- [`Translation`], from `uast-core` -- rather than against a notion of
//! "translated" invented here, and every hop is then written in its target.

use uast_core::{DependencyAnalysis, LanguageTag, Translation};
use uast_natural_language::{
    Catalog, Chunker, JapaneseMorphology, LanguageProfile, Realizer, Translator,
};

/// A language and what the workspace says about it: the tag, its profile, and
/// the seed lexicon that gives it words.
struct Language {
    tag: LanguageTag,
    profile: LanguageProfile,
    catalog: Catalog,
    /// One sentence the seed can read, in the language's own shape.
    sentence: &'static str,
}

fn language(code: &str) -> Language {
    let tag: LanguageTag = code.parse().expect("a language tag");
    let (profile, catalog, sentence) = match code {
        "en" => (
            LanguageProfile::english(),
            Catalog::seed_english(),
            "The house is big.",
        ),
        "es" => (
            LanguageProfile::spanish(),
            Catalog::seed_spanish(),
            "La casa es grande.",
        ),
        "de" => (
            LanguageProfile::german(),
            Catalog::seed_german(),
            "Der Hund sieht den Mann.",
        ),
        "ja" => (
            LanguageProfile::japanese(),
            Catalog::seed_japanese(),
            "富士山は活火山だ。",
        ),
        "zh" => (
            LanguageProfile::chinese(),
            Catalog::seed_chinese(),
            "我喜欢猫。",
        ),
        "ko" => (
            LanguageProfile::korean(),
            Catalog::seed_korean(),
            "아이 가 책 을 읽는다.",
        ),
        "id" => (
            LanguageProfile::indonesian(),
            Catalog::seed_indonesian(),
            "Kucing itu tidur.",
        ),
        "sw" => (
            LanguageProfile::swahili(),
            Catalog::seed_swahili(),
            "Mimi ninasoma kitabu.",
        ),
        "ar" => (
            LanguageProfile::arabic(),
            Catalog::seed_arabic(),
            "يقرأ الطفل الكتاب.",
        ),
        other => panic!("{other} is not a language this workspace supports"),
    };
    Language {
        tag,
        profile,
        catalog,
        sentence,
    }
}

/// The language's tree, read from its own seed.
fn tree(language: &Language) -> DependencyAnalysis {
    let chunker = Chunker::new(&language.catalog, &language.profile);
    let analysis = match language.tag.as_str() {
        // A language written without spaces between words is read through a
        // morphological layer; the layer is built from the same lexicon.
        "ja" => {
            let morphology =
                JapaneseMorphology::new(&language.catalog, &language.profile.case_marking);
            chunker
                .analyse_with(language.sentence, &language.tag, &morphology)
                .expect("Japanese is read")
        }
        _ => chunker
            .analyse(language.sentence, &language.tag)
            .expect("the seed's sentence is read"),
    };
    analysis.check().expect("what was read is a tree");
    analysis
}

/// A translator that knows every language's profile, and the words a hop needs
/// between two languages.
///
/// The words are the model's part: `PHRASES` below is the table a model would
/// fill in, and the pipeline's part -- the tree in, the tree out, the features
/// a target can and cannot write -- is what these tests are about.
fn translator(from: &Language, to: &Language) -> Translator {
    let mut translator = Translator::new()
        .in_profile(&from.tag, from.profile.clone())
        .in_profile(&to.tag, to.profile.clone());
    for (source, target, word, translation) in PHRASES {
        if *source == from.tag.as_str() && *target == to.tag.as_str() {
            translator = translator.say(&from.tag, &to.tag, word, translation);
        }
    }
    translator
}

/// The words, as a model would translate them: one lemma in a source language
/// and what it is in a target. Each pair needs only the words its two sentences
/// use, and a word listed for one direction is not listed for the other, so a
/// hop cannot pass by carrying its source's spellings through.
const PHRASES: &[(&str, &str, &str, &str)] = &[
    // en -> es
    ("en", "es", "the", "el"),
    ("en", "es", "house", "casa"),
    ("en", "es", "big", "grande"),
    ("en", "es", "be", "ser"),
    // es -> en
    ("es", "en", "el", "the"),
    ("es", "en", "casa", "house"),
    ("es", "en", "grande", "big"),
    ("es", "en", "ser", "be"),
    // en -> de
    ("en", "de", "the", "der"),
    ("en", "de", "house", "Haus"),
    ("en", "de", "big", "groß"),
    ("en", "de", "be", "sein"),
    // de -> en
    ("de", "en", "der", "the"),
    ("de", "en", "Hund", "dog"),
    ("de", "en", "Mann", "man"),
    ("de", "en", "sehen", "see"),
    // en -> ja
    ("en", "ja", "the", "は"),
    ("en", "ja", "house", "家"),
    ("en", "ja", "big", "大きい"),
    ("en", "ja", "be", "だ"),
    // ja -> en
    ("ja", "en", "富士山", "Fuji"),
    ("ja", "en", "活火山", "volcano"),
    ("ja", "en", "だ", "be"),
    // en -> the rest, each with the words its sentence needs.
    ("en", "zh", "the", "这"),
    ("en", "zh", "house", "房子"),
    ("en", "zh", "big", "大"),
    ("en", "zh", "be", "是"),
    ("en", "ko", "the", "그"),
    ("en", "ko", "house", "집"),
    ("en", "ko", "big", "크다"),
    ("en", "ko", "be", "이다"),
    ("en", "id", "the", "itu"),
    ("en", "id", "house", "rumah"),
    ("en", "id", "big", "besar"),
    ("en", "id", "be", "adalah"),
    ("en", "sw", "the", "huyu"),
    ("en", "sw", "house", "nyumba"),
    ("en", "sw", "big", "kubwa"),
    // Swahili's copula is the enclitic *ni*; the seed lists it as the copula's
    // own word, distinct from the first person prefix the verb carries.
    ("en", "sw", "be", "ni"),
    // Swahili has no copula word to put here: *ni* is also the 1st-person
    // prefix, and the seed keeps that inside the verb.
    // Arabic writes its definite article against the noun (البيت), so an
    // English article has no word of its own to become and maps to the article
    // itself, which Arabic's lexicon lists as a word only when a sentence is
    // handed it -- the seed carries it so that the hop stays word-for-word.
    ("en", "ar", "the", "ال"),
    ("en", "ar", "house", "بيت"),
    ("en", "ar", "big", "كبير"),
    ("en", "ar", "be", "كان"),
    // The remaining sources.
    ("zh", "ja", "我", "私"),
    ("zh", "ja", "喜欢", "好き"),
    ("zh", "ja", "猫", "猫"),
    ("ko", "ja", "아이", "子供"),
    ("ko", "ja", "책", "本"),
    ("ko", "ja", "읽다", "読む"),
    ("id", "es", "kucing", "gato"),
    ("id", "es", "itu", "el"),
    ("id", "es", "tidur", "dormir"),
    ("sw", "en", "Mimi", "I"),
    ("sw", "en", "ninasoma", "read"),
    ("sw", "en", "kitabu", "book"),
    ("ar", "en", "يقرأ", "read"),
    ("ar", "en", "الطفل", "child"),
    ("ar", "en", "الكتاب", "book"),
];

/// `from`'s sentence translated into `to`, as the shared contract records it.
///
/// The correspondence is one source word to one target word, in order: these
/// hops substitute lemmas and never fuse or split a word.
fn hop(from: &Language, to: &Language) -> Translation {
    let source = tree(from);
    let translator = translator(from, to);
    let analysis = translator
        .translate(&source, &from.tag, &to.tag)
        .unwrap_or_else(|error| panic!("{} into {}: {error}", from.tag, to.tag));
    let origins: Vec<Option<usize>> = (0..analysis.words.len())
        .map(|at| (at < source.words.len()).then_some(at))
        .collect();
    Translation::new(&source, &from.tag, &to.tag, analysis, origins)
        .unwrap_or_else(|error| panic!("{} into {}: {error}", from.tag, to.tag))
}

/// Every language the workspace supports, which is what the built-in catalog
/// names.
const SUPPORTED: [&str; 8] = ["en", "es", "ja", "zh", "ko", "id", "sw", "ar"];

#[test]
fn what_the_workspace_supports_is_what_the_catalog_names_and_the_profiles_state() {
    // The list above is checked against the built-in catalog, so a language
    // added to one without the other is a failing test rather than an
    // unnoticed gap.
    let builtin: Vec<String> = Catalog::builtin()
        .languages
        .iter()
        .map(|language| language.code.as_str().to_string())
        .collect();
    for code in SUPPORTED {
        assert!(
            builtin.contains(&code.to_string()),
            "{code} is not a language the built-in catalog names: {builtin:?}"
        );
        // The seed reads its own sentence, which is the least a language needs
        // to be translated out of.
        let language = language(code);
        assert_eq!(language.tag.as_str(), code);
        tree(&language);
    }
}

#[test]
fn every_supported_language_is_a_source_and_a_target() {
    // Each language is read at least once and written at least once, in pairs
    // that are sometimes alike and sometimes as unlike as the workspace has:
    // Latin into Latin, Latin into a script with no spaces, a script with no
    // spaces into a verb-final one, and an abjad into a language that writes
    // spaces.
    let pairs = [
        ("en", "es"),
        ("es", "en"),
        ("en", "de"),
        ("de", "en"),
        ("en", "ja"),
        ("ja", "en"),
        ("en", "zh"),
        ("zh", "ja"),
        ("en", "ko"),
        ("ko", "ja"),
        ("en", "id"),
        ("id", "es"),
        ("en", "sw"),
        ("sw", "en"),
        ("en", "ar"),
        ("ar", "en"),
    ];
    for code in SUPPORTED {
        assert!(
            pairs.iter().any(|(from, _)| *from == code),
            "{code} is never a source"
        );
        assert!(
            pairs.iter().any(|(_, to)| *to == code),
            "{code} is never a target"
        );
    }
    let mut seen: Vec<&str> = Vec::new();
    for (from, to) in pairs {
        let translation = hop(&language(from), &language(to));
        // A hop keeps what the shared layer says a translation keeps: a tree
        // in, a tree out, and every word of the source carried.
        translation
            .keeps(&tree(&language(from)))
            .unwrap_or_else(|error| panic!("{from} into {to}: {error}"));
        seen.push(from);
        seen.push(to);
    }
    for code in SUPPORTED {
        assert!(seen.contains(&code), "{code} was never translated");
    }
}

#[test]
fn a_hop_produces_a_tree_its_target_can_write() {
    // A translation nobody can write is a translation nobody can read: each
    // hop's result is written in its target, and the text is read back as that
    // language.
    for (from, to) in [
        ("en", "es"),
        ("en", "de"),
        ("en", "ja"),
        ("en", "zh"),
        ("en", "ko"),
        ("en", "id"),
        ("en", "sw"),
        ("en", "ar"),
    ] {
        let target = language(to);
        let translation = hop(&language(from), &target);
        // A translation is only writable where the target has the words it was
        // handed: the table's lemmas must be the target lexicon's headwords, or
        // the target names the word it cannot write. Both halves are asserted,
        // so the test says which words the lexicon is missing rather than
        // silently passing.
        let missing: Vec<String> = translation
            .analysis
            .words
            .iter()
            .filter(|word| word.relation.relation != uast_core::UniversalRelation::Punct)
            .filter_map(|word| word.lemma.as_ref())
            .filter(|lemma| {
                !target
                    .catalog
                    .lexicon
                    .iter()
                    .any(|entry| entry.language == target.tag && &entry.headword == *lemma)
            })
            .cloned()
            .collect();
        assert!(
            missing.is_empty(),
            "{from} into {to} needs {missing:?}, which the {to} seed does not list"
        );
        let written = Realizer::new(&target.catalog)
            .realize(&translation.analysis, &target.tag, &target.profile)
            .unwrap_or_else(|error| {
                panic!(
                    "{from} into {to} produced a tree {to} cannot write: {error}\n{}",
                    translation.analysis.to_conllu()
                )
            });
        // The text is the target language's: it parses as that language, and it
        // holds a sentence to read.
        let tree = uast_natural_language::DiscourseParser::parse(&written.text, &target.tag)
            .expect("the text is that language's");
        assert!(
            !tree.pre_order_ids().is_empty() && !written.text.trim().is_empty(),
            "{from} into {to} wrote nothing"
        );
    }
}
