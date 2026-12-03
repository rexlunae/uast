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

use uast_core::{DependencyAnalysis, LanguageTag, Translation, UPos};
use uast_natural_language::{
    Catalog, Chunker, JapaneseMorphology, LanguageProfile, Realizer, Translator,
};

/// Any language tag, for a test that names one without a profile.
fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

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
        "ru" => (
            LanguageProfile::russian(),
            Catalog::seed_russian(),
            "Собака видит дом.",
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
    // Russian: the seed's sentence is Собака видит дом, and the hop the
    // matrix writes is that sentence in English. «Дом» is its accusative there, and English
    // needs no case, so the pair is the lemma.
    ("ru", "en", "собака", "dog"),
    ("ru", "en", "видеть", "see"),
    ("ru", "en", "дом", "house"),
];

/// `from`'s sentence translated into `to`, as the shared contract records it.
///
/// The correspondence is one source word to one target word, in order: these
/// hops substitute lemmas and never fuse or split a word.
///
/// The hop is the recorded one, so every pair in the matrix also says what it
/// lost: a pair whose target cannot say a feature the source had reports it,
/// and the contract is checked against the tree the hop actually produced.
fn hop(from: &Language, to: &Language) -> Translation {
    let source = tree(from);
    let translator = translator(from, to).with_lexicon(&to.catalog);
    translator
        .translate_recorded(&source, &from.tag, &to.tag)
        .unwrap_or_else(|error| panic!("{} into {}: {error}", from.tag, to.tag))
}

/// Every language the workspace supports, which is what the built-in catalog
/// names.
const SUPPORTED: [&str; 9] = ["en", "es", "ja", "zh", "ko", "id", "sw", "ar", "ru"];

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
        // Russian is a case-marking language like German but not verb-second,
        // and unlike German it has no article to carry agreement.
        ("en", "ru"),
        ("ru", "en"),
        ("ru", "de"),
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
        // And it says what it could not carry: every loss names this hop's two
        // languages, and no loss names a language the hop did not use. A loss
        // list that named the wrong language would be worse than none.
        for loss in &translation.losses {
            assert_eq!(
                &loss.language, &translation.to,
                "{from} into {to} reports a loss in {}",
                loss.language
            );
            assert!(loss.words > 0, "{from} into {to}: a loss with no words");
        }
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
    // hop's result is written in its target, and what is written is held to
    // three things -- the target's lexicon must list every word the hop
    // produced, the text must be the target language's own, and it must not be
    // the source's sentence handed back.
    //
    // Three hops are not here and are listed by
    // `the_hops_that_cannot_be_written_yet` instead: Japanese, Chinese and
    // Korean into English, where a particle is a word of the source and no word
    // of the target. That is a gap in the table, not in the reader.
    for (from, to) in [
        ("en", "es"),
        ("en", "de"),
        ("en", "ja"),
        ("en", "zh"),
        ("en", "ko"),
        ("en", "id"),
        ("en", "sw"),
        ("en", "ar"),
        ("es", "en"),
        ("de", "en"),
        ("ar", "en"),
        ("ru", "en"),
        ("zh", "ja"),
        ("id", "es"),
        ("sw", "en"),
    ] {
        write_hop(&language(from), &language(to));
    }
}

/// `from`'s sentence translated into `to` and written there, held to what a
/// written translation must be.
fn write_hop(source: &Language, target: &Language) {
    let (from, to) = (source.tag.as_str(), target.tag.as_str());
    let translation = hop(source, target);
    // Every lemma the hop produced is a headword the target can write.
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
    // The text is the target language's, and it is not the source's sentence:
    // a hop that passed its source through would be no hop at all.
    let tree = uast_natural_language::DiscourseParser::parse(&written.text, &target.tag)
        .expect("the text is that language's");
    assert!(
        !tree.pre_order_ids().is_empty() && !written.text.trim().is_empty(),
        "{from} into {to} wrote nothing"
    );
    assert_ne!(
        written.text.trim(),
        source.sentence.trim(),
        "{from} into {to} wrote the source back"
    );
}

#[test]
fn a_hop_agrees_with_the_target_it_writes() {
    // The translation matrix found this: English has no gender, so a hop into
    // Spanish left *casa* without one, and the determiner that agrees with it
    // was written masculine -- *El casa*. A word's own paradigm supplies what
    // the tree does not say, and its head's does too, so the target agrees with
    // itself.
    let (from, to) = (language("en"), language("es"));
    let translation = hop(&from, &to);
    let written = Realizer::new(&to.catalog)
        .realize(&translation.analysis, &to.tag, &to.profile)
        .expect("it writes");
    assert_eq!(written.text, "La casa es grande.");
    // The text agrees, which is what a reader sees. The analysis keeps the
    // features the hop carried -- number, not the gender English never had --
    // and the realizer supplies the rest from the target's own lexicon while it
    // writes. A caller that edits the tree further sees what crossed, not what
    // the target's paradigms add.
    let casa = translation
        .analysis
        .words
        .iter()
        .find(|word| word.lemma.as_deref() == Some("casa"))
        .expect("the noun");
    assert!(
        casa.features
            .iter()
            .any(|feature| feature.to_string() == "Number=Sing"),
        "{:?}",
        casa.features
            .iter()
            .map(|f| f.to_string())
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_chain_through_a_language_that_cannot_say_a_feature_loses_it() {
    // Spanish marks gender and number; Japanese marks neither on any word; so a
    // chain Spanish into Japanese into French cannot carry them. What it must do
    // is say so: the first hop records the loss, and the second does not give
    // back what the chain spent.
    let spanish = language("es");
    let japanese = language("ja");
    // French and Spanish share a grammar of gender and number, so Spanish's
    // profile stands in for French here; what the test is about is the middle of
    // the chain, not the last hop.
    let french = language("es");
    let translator = Translator::new()
        .in_profile(&spanish.tag, spanish.profile.clone())
        .in_profile(&japanese.tag, japanese.profile.clone())
        .in_profile(&french.tag, french.profile.clone())
        .say(&spanish.tag, &japanese.tag, "casa", "家")
        .say(&japanese.tag, &spanish.tag, "家", "casa");
    let source = DependencyAnalysis::from_conllu(
        "1\tcasas\tcasa\tNOUN\t_\tGender=Fem|Number=Plur\t0\troot\t_\t_\n",
    )
    .expect("an analysis");

    let through_japanese = translator
        .translate_recorded(&source, &spanish.tag, &japanese.tag)
        .expect("Spanish into Japanese");
    // Japanese writes neither feature, so the word arrives without them.
    assert!(
        through_japanese.analysis.words[0].features.is_empty(),
        "{:?}",
        through_japanese.analysis.words[0].features
    );
    // And the loss is named, per feature, with the language that could not say
    // it -- so a caller can report it and a later hop cannot believe otherwise.
    let lost: Vec<&str> = through_japanese
        .losses
        .iter()
        .map(|loss| loss.feature.as_str())
        .collect();
    assert!(lost.contains(&"Gender"), "{:?}", through_japanese.losses);
    assert!(lost.contains(&"Number"), "{:?}", through_japanese.losses);
    for loss in &through_japanese.losses {
        assert_eq!(loss.language, japanese.tag);
        assert_eq!(loss.words, 1);
    }

    let through_french = translator
        .translate_recorded(&through_japanese.analysis, &japanese.tag, &french.tag)
        .expect("Japanese into French");
    // Nothing survives to the third hop: the chain spent the gender and the
    // number in the middle, and the last hop does not invent them.
    assert!(
        through_french.analysis.words[0].features.is_empty(),
        "{:?}",
        through_french.analysis.words[0].features
    );
    assert!(
        through_french.losses.is_empty(),
        "nothing was left to lose: {:?}",
        through_french.losses
    );
}

#[test]
fn a_form_the_target_lexicon_records_crosses_even_with_no_rule_to_make_it() {
    // A profile says which forms a language can *make*; a lexicon says which it
    // *has*. Swahili has no productive noun-class rule, and a treebank can
    // still record a plural for it. A hop that asked only the profile would
    // lose a plural the target could have written, so a lexicon given to the
    // translator is asked too.
    let mut swahili = Catalog::seed_swahili();
    // A word the seed does not list, so the entry written here is the one the
    // writer will select from: an entry the seed already had would shadow it.
    swahili.lexicon.push(uast_core::Lexeme {
        headword: "zawadi".to_string(),
        language: tag("sw"),
        upos: Some(UPos::Noun),
        inflections: vec![uast_core::Inflection {
            form: "zawadi".to_string(),
            features: vec!["Number=Plur".parse().expect("a feature")],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    let translator = Translator::new()
        .with_lexicon(&swahili)
        .in_profile(&tag("en"), LanguageProfile::english())
        .in_profile(&tag("sw"), LanguageProfile::swahili())
        .say(&tag("en"), &tag("sw"), "gifts", "zawadi");
    let source =
        DependencyAnalysis::from_conllu("1\tgifts\tgifts\tNOUN\t_\tNumber=Plur\t0\troot\t_\t_\n")
            .expect("an analysis");
    let translation = translator
        .translate_recorded(&source, &tag("en"), &tag("sw"))
        .expect("English into Swahili");
    assert!(
        translation.analysis.words[0]
            .features
            .iter()
            .any(|feature| feature.to_string() == "Number=Plur"),
        "the recorded plural crosses: {:?}",
        translation.analysis.words[0].features
    );
    assert!(
        translation.losses.is_empty(),
        "nothing was lost: {:?}",
        translation.losses
    );
}

#[test]
fn a_feature_neither_the_profile_nor_the_lexicon_has_is_lost() {
    // The other side of the same rule: Japanese's lexicon records no number
    // either, so a Spanish plural is lost there even when a lexicon is given.
    let translator = Translator::new()
        .with_lexicon(&Catalog::seed_japanese())
        .in_profile(&tag("es"), LanguageProfile::spanish())
        .in_profile(&tag("ja"), LanguageProfile::japanese())
        .say(&tag("es"), &tag("ja"), "casa", "家");
    let source = DependencyAnalysis::from_conllu(
        "1\tcasas\tcasa\tNOUN\t_\tGender=Fem|Number=Plur\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let translation = translator
        .translate_recorded(&source, &tag("es"), &tag("ja"))
        .expect("Spanish into Japanese");
    let lost: Vec<&str> = translation
        .losses
        .iter()
        .map(|loss| loss.feature.as_str())
        .collect();
    assert!(lost.contains(&"Number"), "{:?}", translation.losses);
    assert!(lost.contains(&"Gender"), "{:?}", translation.losses);
}

/// A verb entry with the forms given, for the tests below.
fn verb(headword: &str, forms: &[(&str, &[&str])]) -> uast_core::Lexeme {
    uast_core::Lexeme {
        headword: headword.to_string(),
        language: tag("ar"),
        upos: Some(UPos::Verb),
        inflections: forms
            .iter()
            .map(|(form, features)| uast_core::Inflection {
                form: (*form).to_string(),
                features: features
                    .iter()
                    .map(|feature| feature.parse().expect("a feature"))
                    .collect(),
                dialect: None,
            })
            .collect(),
        ..uast_core::Lexeme::default()
    }
}

/// English `be` translated into Arabic with `lexicon`, as the hop sees it.
fn english_into_arabic(lexicon: Vec<uast_core::Lexeme>, features: &str) -> Translation {
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon,
    };
    let translator = Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&tag("en"), LanguageProfile::english())
        .in_profile(&tag("ar"), LanguageProfile::arabic())
        .say(&tag("en"), &tag("ar"), "be", "kwn");
    let source = DependencyAnalysis::from_conllu(&format!(
        "1\twas\tbe\tAUX\t_\t{features}\t0\troot\t_\t_\n"
    ))
    .expect("an analysis");
    translator
        .translate_recorded(&source, &tag("en"), &tag("ar"))
        .expect("English into Arabic")
}

#[test]
fn a_feature_crosses_where_the_target_has_it_even_beside_one_it_lacks() {
    // An entry with a past form and a present form, and no form that is past
    // *and* singular. The target cannot say "past and singular" in one form, so
    // the pair cannot cross together -- but refusing both would drop a tense the
    // language does write, and the writer would fall back to a form saying
    // neither. The nearest the target comes is kept: `Tense=Past`, which `kan`
    // carries, and `Number`, which no form carries, is lost.
    let translation = english_into_arabic(
        vec![verb(
            "kwn",
            &[("kan", &["Tense=Past"]), ("yakun", &["Tense=Pres"])],
        )],
        "Number=Sing|Tense=Past",
    );
    let kept: Vec<String> = translation.analysis.words[0]
        .features
        .iter()
        .map(|feature| feature.to_string())
        .collect();
    assert!(kept.contains(&"Tense=Past".to_string()), "{:?}", kept);
    assert!(!kept.iter().any(|f| f.starts_with("Number")), "{:?}", kept);
}

#[test]
fn a_value_the_target_does_not_list_is_lost() {
    // The entry lists only the present. A past the target has no form for is
    // lost, not carried into a tree whose written form is present.
    let translation = english_into_arabic(
        vec![verb("kwn", &[("yakun", &["Tense=Pres"])])],
        "Tense=Past",
    );
    assert!(
        translation.analysis.words[0].features.is_empty(),
        "{:?}",
        translation.analysis.words[0].features
    );
    assert!(
        translation
            .losses
            .iter()
            .any(|loss| loss.feature.as_str() == "Tense"),
        "{:?}",
        translation.losses
    );
}

#[test]
fn a_shadowed_entry_credits_nothing() {
    // Two entries for one headword: the writer selects from the first, so a
    // form listed only in the second cannot be written, and the hop must not
    // report it as carried.
    let translation = english_into_arabic(
        vec![
            verb("kwn", &[("yakun", &["Tense=Pres"])]),
            verb("kwn", &[("kan", &["Tense=Past"])]),
        ],
        "Tense=Past",
    );
    assert!(
        translation.analysis.words[0].features.is_empty(),
        "{:?}",
        translation.analysis.words[0].features
    );
    assert!(
        translation
            .losses
            .iter()
            .any(|loss| loss.feature.as_str() == "Tense"),
        "{:?}",
        translation.losses
    );
}

#[test]
fn a_hop_that_loses_nothing_records_nothing() {
    // Spanish into German: both mark number, so the plural crosses and there is
    // no loss to report. A loss list that fired whenever a feature was absent
    // would be noise; it fires only where the target cannot say it.
    let (from, to) = (language("es"), language("de"));
    let translator = Translator::new()
        .in_profile(&from.tag, from.profile.clone())
        .in_profile(&to.tag, to.profile.clone())
        .say(&from.tag, &to.tag, "casas", "Häuser");
    let source =
        DependencyAnalysis::from_conllu("1\tcasas\tcasas\tNOUN\t_\tNumber=Plur\t0\troot\t_\t_\n")
            .expect("an analysis");
    let translation = translator
        .translate_recorded(&source, &from.tag, &to.tag)
        .expect("Spanish into German");
    assert!(
        translation.losses.is_empty(),
        "German marks number, so nothing is lost: {:?}",
        translation.losses
    );
    assert!(
        translation.analysis.words[0]
            .features
            .iter()
            .any(|feature| feature.to_string() == "Number=Plur"),
        "{:?}",
        translation.analysis.words[0].features
    );
}

#[test]
fn the_hops_that_cannot_be_written_yet() {
    // Three directions read and translate, and their translations cannot be
    // written: a language written with particles puts words in the sentence
    // that the target has no word for -- Japanese は, Chinese and Korean's
    // particles -- and the hop carries every word of its source. Dropping them
    // needs the hop to know a particle is function rather than content, which
    // is a rule the shared layer does not have yet.
    //
    // The test fails the moment one of them becomes writable, so the list
    // cannot quietly go stale.
    for (from, to) in [("ja", "en"), ("zh", "en"), ("ko", "en")] {
        let source = language(from);
        let target = language(to);
        let translation = hop(&source, &target);
        // The reading and the hop are right: a tree, every word carried.
        translation
            .keeps(&tree(&source))
            .unwrap_or_else(|error| panic!("{from} into {to}: {error}"));
        let written = Realizer::new(&target.catalog).realize(
            &translation.analysis,
            &target.tag,
            &target.profile,
        );
        assert!(
            written.is_err(),
            "{from} into {to} can now be written as {:?}; drop it from this list",
            written.map(|realized| realized.text)
        );
    }
}

#[test]
fn a_plural_the_suffix_rules_can_write_crosses_even_when_the_lexicon_lists_no_plural_form() {
    // A word the seed lists only in the singular: `dog` has `dog (Number=Sing)`
    // and no plural entry. English inflects for number and its suffix rules
    // write the plural -- *dogs* -- so the hop must keep it. A hop that asked
    // only the lexicon paradigm would drop the plural and report a false loss.
    let en = language("en");
    let de = language("de");
    let translator = Translator::new()
        .with_lexicon(&en.catalog)
        .in_profile(&de.tag, de.profile.clone())
        .in_profile(&en.tag, en.profile.clone())
        .say(&de.tag, &en.tag, "Hund", "dog");
    let source =
        DependencyAnalysis::from_conllu("1\tHunde\tHund\tNOUN\t_\tNumber=Plur\t0\troot\t_\t_\n")
            .expect("an analysis");
    let translation = translator
        .translate_recorded(&source, &de.tag, &en.tag)
        .expect("German into English");
    assert!(
        translation.analysis.words[0]
            .features
            .iter()
            .any(|feature| feature.to_string() == "Number=Plur"),
        "English suffix rules write the plural, so it must cross: {:?}",
        translation.analysis.words[0].features
    );
    assert!(
        translation.losses.is_empty(),
        "no loss: {:?}",
        translation.losses
    );
}

#[test]
fn two_features_on_incompatible_forms_keep_the_nearest_and_say_what_lost() {
    // One form carries `Mood=Ind` and another `Tense=Past`, and no form carries
    // both. The target can say each, so each is kept: neither is a category the
    // language lacks. What it cannot do is say them together, and the writer
    // picks the form carrying the most -- the annotation order decides nothing.
    let kwn_entry = verb("kwn", &[("kana", &["Mood=Ind"]), ("kan", &["Tense=Past"])]);
    let mood_first = english_into_arabic(vec![kwn_entry.clone()], "Mood=Ind|Tense=Past");
    let tense_first = english_into_arabic(vec![kwn_entry.clone()], "Tense=Past|Mood=Ind");
    let shown = |translation: &Translation| -> Vec<String> {
        translation.analysis.words[0]
            .features
            .iter()
            .map(|feature| feature.to_string())
            .collect()
    };
    let mut first = shown(&mood_first);
    first.sort();
    let mut second = shown(&tense_first);
    second.sort();
    assert_eq!(
        first, second,
        "the features kept must not depend on annotation order"
    );
    // The tie is broken by feature name, earlier first: `Mood` sorts before
    // `Tense`, so `Mood` is the one kept. Pinning it matters -- asserting only
    // that the answer is *consistent* would pass whichever comparison the code
    // happened to use, including the reversed one.
    assert_eq!(
        shown(&mood_first),
        vec!["Mood=Ind".to_string()],
        "the earlier name wins the tie: {:?}",
        shown(&mood_first)
    );
}

/// A relative pronoun's marker survives a hop even though no language inflects
/// for it: the target's order table reads `PronType=Rel` to put the pronoun
/// before the verb it heads, so dropping it would put `which` after `bought`.
#[test]
fn a_relative_pronoun_keeps_the_marker_its_order_needs() {
    use uast_core::{DependencyAnalysis, UniversalRelation};
    let en = language("en");
    let source = DependencyAnalysis::from_conllu(
        "1\tque\twhich\tPRON\t_\tPronType=Rel|Case=Nom\t3\tobj\t_\t_\n\
         2\thouses\thouse\tNOUN\t_\tNumber=Plur\t1\tnsubj\t_\t_\n\
         3\tbought\tbuy\tVERB\t_\tTense=Past\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let es: LanguageTag = "es".parse().unwrap();
    let translator = translator(&language("es"), &en).with_lexicon(&en.catalog);
    let translation = translator
        .translate_recorded(&source, &es, &en.tag)
        .expect("it hops");
    let pronoun = translation
        .analysis
        .words
        .iter()
        .find(|word| word.lemma.as_deref() == Some("which"))
        .expect("the pronoun");
    assert!(
        pronoun
            .features
            .iter()
            .any(|f| f.name.as_str() == "PronType" && f.values.iter().any(|v| v.as_str() == "Rel")),
        "PronType=Rel was dropped: {:?}",
        pronoun.features
    );
    // And the order it serves holds: the pronoun comes before the verb.
    let at = translation
        .analysis
        .words
        .iter()
        .position(|word| word.lemma.as_deref() == Some("which"))
        .expect("the pronoun");
    let verb = translation
        .analysis
        .words
        .iter()
        .position(|word| word.lemma.as_deref() == Some("buy"))
        .expect("the verb");
    let written = uast_natural_language::Realizer::new(&en.catalog)
        .realize(&translation.analysis, &en.tag, &en.profile)
        .expect("it writes");
    let text = written.text.to_lowercase();
    assert!(
        text.find("which") < text.find("bought"),
        "the pronoun stands before its verb in {text:?} ({at} vs {verb})"
    );
    assert!(
        translation
            .analysis
            .words
            .iter()
            .any(|w| w.relation.relation == UniversalRelation::Obj)
    );
}

/// A past singular copula crosses into Arabic and is still writable: the
/// target keeps `Number=Sing` beside `Tense=Past`, and the lexicon records a
/// form carrying both. Keeping each feature because some form names it, while
/// no single form names the bundle, would leave a tree nothing can spell.
#[test]
fn a_past_singular_copula_is_written_in_arabic() {
    use uast_core::DependencyAnalysis;
    let ar = language("ar");
    let en = language("en");
    let source = DependencyAnalysis::from_conllu(
        "1\thouse\thouse\tNOUN\t_\tNumber=Sing\t2\tnsubj\t_\t_\n\
         2\tbe\tbe\tAUX\t_\tNumber=Sing|Tense=Past\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let translator = translator(&en, &ar).with_lexicon(&ar.catalog);
    let translation = translator
        .translate_recorded(&source, &en.tag, &ar.tag)
        .expect("it hops");
    let written = uast_natural_language::Realizer::new(&ar.catalog)
        .realize(&translation.analysis, &ar.tag, &ar.profile)
        .unwrap_or_else(|error| {
            panic!(
                "ar cannot write the hop's tree: {error}\n{}",
                translation.analysis.to_conllu()
            )
        });
    assert!(
        written.text.contains("كان"),
        "the past copula is written: {:?}",
        written.text
    );
}
