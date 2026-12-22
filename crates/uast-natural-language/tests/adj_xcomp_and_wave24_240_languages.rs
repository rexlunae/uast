//! Milestone 34 integration tests:
//! 1. Predicate adjectives with infinitival `Xcomp` complements (`uast:ready` and
//!    `uast:happy`) across 6 languages:
//!    - English (`ready to read`, `happy to see`)
//!    - Russian short-form agreeing predicates (`готов`/`готова`/`готовы`,
//!      `рад`/`рада`/`рады`, zero present copula, `был`/`была`/`были` past,
//!      bare infinitive `Xcomp`, and honest refusal on genderless singular subjects)
//!    - German extraposed `zu`-infinitives (`bereit, das Buch zu lesen`,
//!      `froh, den Hund zu sehen`)
//!    - French `prêt à` / `content de` + infinitive
//!    - Spanish `estar listo para` / `estar contento de` + infinitive
//!    - Esperanto `preta` / `feliĉa` + bare infinitive
//! 2. Wave-24 built-in world languages (`230 -> 240` built-ins, including the
//!    35th and 36th world scripts Limbu and Tai Le):
//!    `lif`, `tdd`, `ty`, `ss`, `nd`, `kg`, `kr`, `hz`, `mh`, `oj`.

use uast_core::{LanguageTag, UniversalRelation, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let src = tag(from);
    let dst = tag(to);
    SentenceAnalysis::read(text, &src)
        .unwrap_or_else(|e| panic!("read({from}, {text:?}) failed: {e}"))
        .realize(&src, &dst, &[])
        .unwrap_or_else(|e| panic!("realize({from}->{to}, {text:?}) failed: {e}"))
}

#[test]
fn predicate_adjectives_with_infinitive_xcomp_transfer_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English `ready to read` analysis lowers to all 6 targets without reparsing.
    let en_ready = SentenceAnalysis::read("The child is ready to read the book.", &en)
        .expect("reads English ready to read");
    assert!(
        en_ready
            .analysis
            .words
            .iter()
            .any(|w| w.lemma.as_deref() == Some("read")
                && w.relation.relation == UniversalRelation::Xcomp),
        "infinitive complement must attach as Xcomp: {:?}",
        en_ready.analysis.words
    );
    assert_eq!(
        en_ready.realize(&en, &ru, &[]).expect("en->ru ready"),
        "Ребёнок готов читать книгу."
    );
    assert_eq!(
        en_ready.realize(&en, &de, &[]).expect("en->de ready"),
        "Das Kind ist bereit, das Buch zu lesen."
    );
    assert_eq!(
        en_ready.realize(&en, &fr, &[]).expect("en->fr ready"),
        "L'enfant est prêt à lire le livre."
    );
    assert_eq!(
        en_ready.realize(&en, &es, &[]).expect("en->es ready"),
        "El niño está listo para leer el libro."
    );
    assert_eq!(
        en_ready.realize(&en, &eo, &[]).expect("en->eo ready"),
        "La infano estas preta legi la libron."
    );

    // 2. One English `happy to see` analysis lowers to all 6 targets without reparsing.
    let en_happy = SentenceAnalysis::read("The child is happy to see the dog.", &en)
        .expect("reads English happy to see");
    assert_eq!(
        en_happy.realize(&en, &ru, &[]).expect("en->ru happy"),
        "Ребёнок рад видеть собаку."
    );
    assert_eq!(
        en_happy.realize(&en, &de, &[]).expect("en->de happy"),
        "Das Kind ist froh, den Hund zu sehen."
    );
    assert_eq!(
        en_happy.realize(&en, &fr, &[]).expect("en->fr happy"),
        "L'enfant est content de voir le chien."
    );
    assert_eq!(
        en_happy.realize(&en, &es, &[]).expect("en->es happy"),
        "El niño está contento de ver el perro."
    );
    assert_eq!(
        en_happy.realize(&en, &eo, &[]).expect("en->eo happy"),
        "La infano estas feliĉa vidi la hundon."
    );

    // 3. Russian feminine/plural/past/negated short-form predicates (`готов`/`рад`).
    assert_eq!(
        translate_one("en", "ru", "The dog is ready to see the house."),
        "Собака готова видеть дом."
    );
    assert_eq!(
        translate_one("en", "ru", "The children are ready to read the books."),
        "Дети готовы читать книги."
    );
    assert_eq!(
        translate_one("en", "ru", "The child was ready to read the book."),
        "Ребёнок был готов читать книгу."
    );
    assert_eq!(
        translate_one("en", "ru", "The dog was ready to see the house."),
        "Собака была готова видеть дом."
    );
    assert_eq!(
        translate_one("en", "ru", "The child is not ready to read the book."),
        "Ребёнок не готов читать книгу."
    );
    assert_eq!(
        translate_one("en", "ru", "The dog is happy to see the house."),
        "Собака рада видеть дом."
    );
    assert_eq!(
        translate_one("en", "ru", "The children are happy to see the dog."),
        "Дети рады видеть собаку."
    );

    // 4. One Russian analysis lowers cleanly to all other 5 targets.
    let ru_ready = SentenceAnalysis::read("Ребёнок готов читать книгу.", &ru)
        .expect("reads Russian готов читать");
    assert_eq!(
        ru_ready.realize(&ru, &en, &[]).expect("ru->en ready"),
        "Child is ready to read book."
    );
    assert_eq!(
        ru_ready.realize(&ru, &eo, &[]).expect("ru->eo ready"),
        "Infano estas preta legi libron."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок был готов читать книгу."),
        "Child was ready to read book."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок не готов читать книгу."),
        "Child is not ready to read book."
    );
    assert_eq!(
        translate_one("ru", "en", "Собака рада видеть дом."),
        "Dog is happy to see house."
    );

    // 5. German extraposed `zu`-infinitive parses and lowers across targets.
    let de_ready = SentenceAnalysis::read("Das Kind ist bereit, das Buch zu lesen.", &de)
        .expect("reads German bereit, das Buch zu lesen");
    assert_eq!(
        de_ready.realize(&de, &en, &[]).expect("de->en ready"),
        "The child is ready to read the book."
    );
    assert_eq!(
        de_ready.realize(&de, &ru, &[]).expect("de->ru ready"),
        "Ребёнок готов читать книгу."
    );
    assert_eq!(
        de_ready.realize(&de, &fr, &[]).expect("de->fr ready"),
        "L'enfant est prêt à lire le livre."
    );
    assert_eq!(
        de_ready.realize(&de, &es, &[]).expect("de->es ready"),
        "El niño está listo para leer el libro."
    );
    assert_eq!(
        de_ready.realize(&de, &eo, &[]).expect("de->eo ready"),
        "La infano estas preta legi la libron."
    );
    assert_eq!(
        translate_one("de", "en", "Das Kind ist froh, den Hund zu sehen."),
        "The child is happy to see the dog."
    );

    // 6. French `prêt à` / `content de`, Spanish `estar listo para` / `contento de`,
    //    and Esperanto `preta` / `feliĉa` lower back to English & Russian.
    assert_eq!(
        translate_one("fr", "en", "L'enfant est prêt à lire le livre."),
        "The child is ready to read the book."
    );
    assert_eq!(
        translate_one("fr", "ru", "L'enfant est content de voir le chien."),
        "Ребёнок рад видеть собаку."
    );
    assert_eq!(
        translate_one("es", "en", "El niño está listo para leer el libro."),
        "The child is ready to read the book."
    );
    assert_eq!(
        translate_one("es", "ru", "El niño está contento de ver el perro."),
        "Ребёнок рад видеть собаку."
    );
    assert_eq!(
        translate_one("eo", "en", "La infano estas preta legi la libron."),
        "The child is ready to read the book."
    );
    assert_eq!(
        translate_one("eo", "de", "La infano estas feliĉa vidi la hundon."),
        "Das Kind ist froh, den Hund zu sehen."
    );

    // 7. Standalone `ready` / `happy` without `Xcomp`, plus negated `Xcomp`
    //    clauses across German, French, and Spanish.
    assert_eq!(
        translate_one("en", "ru", "The child is ready."),
        "Ребёнок готов."
    );
    assert_eq!(
        translate_one("en", "es", "The child is ready."),
        "El niño está listo."
    );
    assert_eq!(
        translate_one("en", "de", "The child is not ready to read the book."),
        "Das Kind ist nicht bereit, das Buch zu lesen."
    );
    assert_eq!(
        translate_one("de", "en", "Das Kind ist nicht bereit, das Buch zu lesen."),
        "The child is not ready to read the book."
    );
    assert_eq!(
        translate_one("en", "fr", "The child is not ready to read the book."),
        "L'enfant n'est pas prêt à lire le livre."
    );
    assert_eq!(
        translate_one("fr", "en", "L'enfant n'est pas prêt à lire le livre."),
        "The child is not ready to read the book."
    );
    assert_eq!(
        translate_one("en", "es", "The child is not ready to read the book."),
        "El niño no está listo para leer el libro."
    );
    assert_eq!(
        translate_one("es", "en", "El niño no está listo para leer el libro."),
        "The child is not ready to read the book."
    );

    // 8. Honest refusals:
    //    - Russian short-form `готов`/`рад` refuses genderless singular `I`.
    //    - French/Spanish reject mismatched adjective infinitive markers.
    let en_i_ready = SentenceAnalysis::read("I am ready to read the book.", &en)
        .expect("reads I am ready to read the book");
    assert!(
        en_i_ready.realize(&en, &ru, &[]).is_err(),
        "Russian `готов` must refuse genderless singular pronoun `I`"
    );
    assert!(
        SentenceAnalysis::read("L'enfant est prêt de lire le livre.", &fr).is_err(),
        "French `prêt` requires `à`, not `de`"
    );
    assert!(
        SentenceAnalysis::read("El niño está contento para ver el libro.", &es).is_err(),
        "Spanish `contento` requires `de`, not `para`"
    );

    // 9. Regressions for Devin Review findings on Adj+Xcomp:
    //    - Spanish `ser listo` ("clever") is NOT `uast:ready` ("ready").
    let es_ser_listo =
        SentenceAnalysis::read("El niño es listo.", &es).expect("reads Spanish El niño es listo.");
    assert!(
        es_ser_listo.realize(&es, &en, &[]).is_err(),
        "Spanish `ser listo` (clever) must not be mistranslated as `ready`"
    );
    //    - German copular infinitive places `zu` before `sein` (`groß zu sein`).
    assert_eq!(
        translate_one("en", "de", "The child is happy to be big."),
        "Das Kind ist froh, groß zu sein."
    );
    assert_eq!(
        translate_one("de", "en", "Das Kind ist froh, groß zu sein."),
        "The child is happy to be big."
    );
    //    - Inverted yes/no question with `Adj + Xcomp` (`Is the child ready to read the book?`).
    assert_eq!(
        translate_one("en", "ru", "Is the child ready to read the book?"),
        "Ребёнок готов читать книгу?"
    );
    //    - German object-first ditransitive `zu`-infinitive (`das Buch dem Kind zu geben`).
    assert_eq!(
        translate_one(
            "de",
            "en",
            "Das Kind ist bereit, das Buch dem Kind zu geben."
        ),
        "The child is ready to give the child the book."
    );
    //    - German `has_zu_inf` lookahead does not steal `zu lesen` across `und`.
    assert_eq!(
        translate_one(
            "de",
            "en",
            "Das Kind ist bereit und der Hund ist bereit, das Buch zu lesen."
        ),
        "The child is ready and the dog is ready to read the book."
    );
    //    - Reflexive binding walks through `ready`/`happy` `Xcomp` (`ready to see myself` rejected).
    assert!(
        SentenceAnalysis::read("The child is ready to see myself.", &en).is_err(),
        "3rd-person subject `The child` must reject 1st-person reflexive `myself` inside `ready to`"
    );
}

#[test]
fn wave24_ten_languages_reach_240_builtins_and_36_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 240,
        "expected at least 240 built-in languages after Wave 24, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let catalog = Catalog::builtin();
    let store = PackStore::with_builtins();

    let cases: &[(&str, &str, &str, &str, &str, WritingSystem)] = &[
        (
            "lif",
            "ᤜᤡᤶ ᤕᤢᤶᤒᤠ ᤘᤠ.",
            "ᤜᤡᤶ ᤕᤢᤶᤒᤠ ᤔᤣᤴ ᤘᤠ.",
            "ᤁᤥᤆᤢ ᤜᤡᤶ ᤏᤡᤛᤢ.",
            "ᤜᤡᤱᤛᤠ ᤛᤠᤐᤗᤠ ᤏᤡᤖᤢ.",
            WritingSystem::Limbu,
        ),
        (
            "tdd",
            "ᥞᥫᥢᥰ ᥕᥬᥱ.",
            "ᥞᥫᥢᥰ ᥟᥛᥱ ᥕᥬᥱ.",
            "ᥛᥣᥴ ᥞᥢᥴ ᥞᥫᥢᥰ.",
            "ᥘᥧᥐ ᥟᥣᥢᥱ ᥘᥤᥐ.",
            WritingSystem::TaiLe,
        ),
        (
            "ty",
            "Rahi te fare.",
            "Aita rahi te fare.",
            "Ite te urī te fare.",
            "Taiʻo te tamariʻi te puta.",
            WritingSystem::Latin,
        ),
        (
            "ss",
            "Indlu inkhulu.",
            "Indlu ayi inkhulu.",
            "Inja ibona indlu.",
            "Umntfwana ufundza incwadzi.",
            WritingSystem::Latin,
        ),
        (
            "nd",
            "Umuzi mkhulu.",
            "Umuzi kawu mkhulu.",
            "Inja ibona umuzi.",
            "Umntwana ubala ugwalo.",
            WritingSystem::Latin,
        ),
        (
            "kg",
            "Nzo ke nene.",
            "Nzo ke nene ve.",
            "Mbwa mona nzo.",
            "Mwana tanga nkanda.",
            WritingSystem::Latin,
        ),
        (
            "kr",
            "Fatto kura.",
            "Fatto kura gənyi.",
            "Keri fatto curin.",
            "Tada kitawu kərajin.",
            WritingSystem::Latin,
        ),
        (
            "hz",
            "Ondjuwo ri onene.",
            "Ondjuwo ka ri onene.",
            "Ombwa muna ondjuwo.",
            "Omuatje lesa embo.",
            WritingSystem::Latin,
        ),
        (
            "mh",
            "Em̧ ej kilep.",
            "Em̧ ejjab kilep.",
            "Kidu lale em̧.",
            "Ajri riit bok.",
            WritingSystem::Latin,
        ),
        (
            "oj",
            "Wiigiwaam micha.",
            "Wiigiwaam gaawiin micha.",
            "Animosh waabandaan wiigiwaam.",
            "Abinoojiinh agindaan mazinaigan.",
            WritingSystem::Latin,
        ),
    ];

    for &(code, cop_aff, cop_neg, verb_see, verb_read, ref expected_script) in cases {
        let lang = tag(code);
        assert_eq!(
            translate_one("en", code, "The house is big."),
            cop_aff,
            "en -> {code} copular affirmative"
        );
        assert_eq!(
            translate_one("en", code, "The house is not big."),
            cop_neg,
            "en -> {code} copular negative"
        );
        assert_eq!(
            translate_one("en", code, "The dog sees the house."),
            verb_see,
            "en -> {code} transitive see"
        );
        assert_eq!(
            translate_one("en", code, "The child reads the book."),
            verb_read,
            "en -> {code} transitive read"
        );

        // Verify negative copular round-trips back to English for every Wave-24 language.
        let neg_back = translate_one(code, "en", cop_neg);
        assert!(
            matches!(
                neg_back.as_str(),
                "The house is not big." | "House is not big."
            ),
            "{code} -> en copular negative round-trip was {neg_back:?}"
        );

        // One source analysis lowers to multiple targets (`en` and `zh`).
        let analyzed_cop = SentenceAnalysis::read(cop_aff, &lang)
            .unwrap_or_else(|e| panic!("read({code}, {cop_aff:?}) failed: {e}"));
        let en_cop = analyzed_cop
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("{code} -> en copular failed: {e}"));
        assert!(
            matches!(en_cop.as_str(), "The house is big." | "House is big."),
            "{code} -> en copular was {en_cop:?}"
        );
        assert_eq!(
            analyzed_cop
                .realize(&lang, &zh, &[])
                .unwrap_or_else(|e| panic!("{code} -> zh copular failed: {e}")),
            "房子是大。",
            "{code} -> zh copular"
        );

        let analyzed_see = SentenceAnalysis::read(verb_see, &lang)
            .unwrap_or_else(|e| panic!("read({code}, {verb_see:?}) failed: {e}"));
        let en_see = analyzed_see
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("{code} -> en see failed: {e}"));
        assert!(
            matches!(
                en_see.as_str(),
                "The dog sees the house." | "Dog sees house."
            ),
            "{code} -> en see was {en_see:?}"
        );
        assert_eq!(
            analyzed_see
                .realize(&lang, &zh, &[])
                .unwrap_or_else(|e| panic!("{code} -> zh see failed: {e}")),
            "狗看房子。",
            "{code} -> zh see"
        );

        // Auto-detection identifies the language and its writing system.
        // For Swati (`ss`), `"Inja ibona indlu."` is genuinely shared with Zulu
        // (`zu`), so auto-detection is tested on the uniquely Swati sentence
        // `"Umntfwana ufundza incwadzi."`.
        let detect_sample = if code == "ss" { verb_read } else { verb_see };
        let detected = store
            .detect_language(detect_sample)
            .unwrap_or_else(|| panic!("expected detection for {detect_sample:?} ({code})"));
        assert_eq!(
            detected.as_str(),
            code,
            "auto-detect failed for {code} on {detect_sample:?}: got {:?}",
            detected
        );
        let record = catalog
            .languages
            .iter()
            .find(|lang| lang.code.as_str() == code)
            .unwrap_or_else(|| panic!("missing catalog record for {code}"));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(expected_script),
            "unexpected script for {code}"
        );
    }

    // Limbu pre-verbal negation on lexical verbs round-trips cleanly.
    assert_eq!(
        translate_one("en", "lif", "The dog does not see the house."),
        "ᤁᤥᤆᤢ ᤜᤡᤶ ᤔᤣᤴ ᤏᤡᤛᤢ."
    );
    assert_eq!(
        translate_one("lif", "en", "ᤁᤥᤆᤢ ᤜᤡᤶ ᤔᤣᤴ ᤏᤡᤛᤢ."),
        "Dog does not see house."
    );
}
