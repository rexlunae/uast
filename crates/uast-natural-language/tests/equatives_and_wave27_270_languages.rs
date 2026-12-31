use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let from_tag = tag(from);
    let to_tag = tag(to);
    let analysis = SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|e| panic!("read({from}, {text:?}) failed: {e}"));
    analysis
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|e| panic!("realize({from}->{to}, {text:?}) failed: {e}"))
}

#[test]
fn equative_comparisons_transfer_across_six_languages_from_one_analysis() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English analysis lowers to all 6 languages without reparsing
    //    (Russian masculine/feminine agreement on `такой же` / `такая же` + `, как`,
    //    German nominative `wie das Haus` / `wie der Hund`, French `aussi ... que`,
    //    Spanish `tan ... como`, Esperanto `tiel ... kiel`).
    let en_fem = SentenceAnalysis::read("The dog is as big as the house.", &en)
        .expect("reads English equative");
    assert_eq!(
        en_fem.realize(&en, &en, &[]).expect("en->en"),
        "The dog is as big as the house."
    );
    assert_eq!(
        en_fem.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака такая же большая, как дом."
    );
    assert_eq!(
        en_fem.realize(&en, &de, &[]).expect("en->de"),
        "Der Hund ist so groß wie das Haus."
    );
    assert_eq!(
        en_fem.realize(&en, &fr, &[]).expect("en->fr"),
        "Le chien est aussi grand que la maison."
    );
    assert_eq!(
        en_fem.realize(&en, &es, &[]).expect("en->es"),
        "El perro es tan grande como la casa."
    );
    assert_eq!(
        en_fem.realize(&en, &eo, &[]).expect("en->eo"),
        "La hundo estas tiel granda kiel la domo."
    );

    // 2. Masculine subject in Russian (`Дом такой же большой, как собака.`) and
    //    nominative masculine standard in German (`wie der Hund`).
    let en_masc = SentenceAnalysis::read("The house is as big as the dog.", &en)
        .expect("reads English equative with house subject");
    assert_eq!(
        en_masc.realize(&en, &ru, &[]).expect("en->ru masc"),
        "Дом такой же большой, как собака."
    );
    assert_eq!(
        en_masc.realize(&en, &de, &[]).expect("en->de nom standard"),
        "Das Haus ist so groß wie der Hund."
    );
    assert_eq!(
        en_masc.realize(&en, &fr, &[]).expect("en->fr fem"),
        "La maison est aussi grande que le chien."
    );

    // 3. Negated equatives across all 6 languages.
    let en_neg = SentenceAnalysis::read("The dog is not as big as the house.", &en)
        .expect("reads negated English equative");
    assert_eq!(
        en_neg.realize(&en, &ru, &[]).expect("en->ru neg"),
        "Собака не такая же большая, как дом."
    );
    assert_eq!(
        en_neg.realize(&en, &de, &[]).expect("en->de neg"),
        "Der Hund ist nicht so groß wie das Haus."
    );
    assert_eq!(
        en_neg.realize(&en, &fr, &[]).expect("en->fr neg"),
        "Le chien n'est pas aussi grand que la maison."
    );
    assert_eq!(
        en_neg.realize(&en, &es, &[]).expect("en->es neg"),
        "El perro no es tan grande como la casa."
    );
    assert_eq!(
        en_neg.realize(&en, &eo, &[]).expect("en->eo neg"),
        "La hundo ne estas tiel granda kiel la domo."
    );

    // 4. Reverse parsing from Russian, German (main + subordinate), French, Spanish, Esperanto.
    let ru_eq = SentenceAnalysis::read("Собака такая же большая, как дом.", &ru)
        .expect("reads Russian equative");
    assert_eq!(
        ru_eq.realize(&ru, &en, &[]).expect("ru->en"),
        "Dog is as big as house."
    );
    assert_eq!(
        ru_eq.realize(&ru, &de, &[]).expect("ru->de"),
        "Hund ist so groß wie Haus."
    );
    assert_eq!(
        ru_eq.realize(&ru, &es, &[]).expect("ru->es"),
        "Perro es tan grande como casa."
    );
    assert_eq!(
        translate_one("ru", "en", "Собака не была такая же большая, как дом."),
        "Dog was not as big as house."
    );
    // Coordinated Russian equatives enforce case agreement between the equative
    // modifier (`такие` Nom vs `такими` Ins) and the plural predicate adjective
    // (`большие` Nom vs `большими` Ins).
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "Собака и ребёнок были такими же большими, как дом."
        ),
        "Dog and child were as big as house."
    );
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "Собака и ребёнок были такие же большие, как дом."
        ),
        "Dog and child were as big as house."
    );
    assert!(
        SentenceAnalysis::read("Собака и ребёнок были такими же большие, как дом.", &ru).is_err(),
        "coordinated Russian equative must reject instrumental `такими` with nominative `большие`"
    );
    assert!(
        SentenceAnalysis::read("Собака и ребёнок были такие же большими, как дом.", &ru).is_err(),
        "coordinated Russian equative must reject nominative `такие` with instrumental `большими`"
    );
    assert_eq!(
        translate_one("de", "en", "Der Hund ist so groß wie das Haus."),
        "The dog is as big as the house."
    );
    assert_eq!(
        translate_one(
            "de",
            "en",
            "Das Kind weiß, dass der Hund so groß wie das Haus ist."
        ),
        "The child knows that the dog is as big as the house."
    );
    assert_eq!(
        translate_one(
            "de",
            "en",
            "Das Kind weiß, dass der Hund so groß ist wie das Haus."
        ),
        "The child knows that the dog is as big as the house."
    );
    // Russian instrumental past equative (`Собака была такой же большой, как дом.`).
    assert_eq!(
        translate_one("ru", "en", "Собака была такой же большой, как дом."),
        "Dog was as big as house."
    );
    assert_eq!(
        translate_one("ru", "ru", "Собака была такой же большой, как дом."),
        "Собака была такой же большой, как дом."
    );
    assert!(
        SentenceAnalysis::read("Собака была такой же большая, как дом.", &ru).is_err(),
        "Russian equative case mismatch (Ins `такой` + Nom `большая`) must be refused"
    );
    assert_eq!(
        translate_one("fr", "en", "Le chien est aussi grand que la maison."),
        "The dog is as big as the house."
    );
    assert_eq!(
        translate_one("es", "en", "El perro es tan grande como la casa."),
        "The dog is as big as the house."
    );
    assert_eq!(
        translate_one("eo", "en", "La hundo estas tiel granda kiel la domo."),
        "The dog is as big as the house."
    );

    // 5. Disambiguation & agreement guards:
    //    - French `aussi` without `que` remains additive `also`, NOT equative (on Adj, Noun, or Verb).
    assert_eq!(
        translate_one("fr", "en", "Le chien est aussi grand."),
        "The dog is also big."
    );
    assert_eq!(
        translate_one("fr", "en", "L'enfant aussi lit le livre."),
        "The child also reads the book."
    );
    assert_eq!(
        translate_one("fr", "en", "Le chien est aussi un enfant."),
        "The dog is a child also."
    );
    //    - Standalone French `Aussi.` keeps its additive reading (`Also.`).
    assert_eq!(translate_one("fr", "en", "Aussi."), "Also.");
    //    - French `aussi plus grand que` parses as additive `also` + comparative `bigger than`.
    assert_eq!(
        translate_one("fr", "en", "Le chien est aussi plus grand que l'enfant."),
        "The dog is also bigger than the child."
    );
    //    - French attributive comparative keeps its `que` standard attached to `grand`, not `voit`.
    let fr_attr_cmp =
        SentenceAnalysis::read("L'enfant voit un homme plus grand que le chien.", &fr)
            .expect("reads French attributive comparative");
    let grand_idx = fr_attr_cmp
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("grand"))
        .expect("grand");
    let chien_idx = fr_attr_cmp
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("chien"))
        .expect("chien");
    assert_eq!(
        fr_attr_cmp.analysis.words[chien_idx].head,
        Some(grand_idx),
        "French attributive comparative standard `que le chien` must attach to `grand`"
    );
    assert_eq!(
        fr_attr_cmp.realize(&fr, &en, &[]).expect("fr->en attr cmp"),
        "The child sees a man bigger than the dog."
    );
    //    - Incomplete English equative (`as big` without `as NP`) is refused honestly.
    assert!(
        SentenceAnalysis::read("The dog is as big.", &en).is_err(),
        "bare `as big` without equative standard must be refused"
    );
    //    - Russian gender mismatch on `такой` (`*Собака такой же большая, как дом.`) is refused.
    assert!(
        SentenceAnalysis::read("Собака такой же большая, как дом.", &ru).is_err(),
        "Russian equative `такой` must agree in gender with subject `Собака`"
    );
}

#[test]
fn wave27_ten_languages_reach_270_builtins_and_42_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 270,
        "expected at least 270 built-in languages after Wave 27, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let catalog = Catalog::builtin();
    let store = PackStore::with_builtins();

    struct WaveCase {
        code: &'static str,
        cop_aff: &'static str,
        cop_neg: &'static str,
        verb_see: &'static str,
        verb_read: &'static str,
        verb_neg_see: &'static str,
        expected_script: WritingSystem,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "smp",
            cop_aff: "ࠁࠉࠕ ࠂࠃࠅࠋ.",
            cop_neg: "ࠁࠉࠕ ࠋࠀ ࠂࠃࠅࠋ.",
            verb_see: "ࠊࠋࠁ ࠓࠀࠄ ࠁࠉࠕ.",
            verb_read: "ࠉࠋࠃ ࠒࠓࠀ ࠎࠐࠓ.",
            verb_neg_see: "ࠊࠋࠁ ࠋࠀ ࠓࠀࠄ ࠁࠉࠕ.",
            expected_script: WritingSystem::Samaritan,
        },
        WaveCase {
            code: "sjo",
            cop_aff: "ᠪᠣᠣ ᠠᠮᠪᠠ.",
            cop_neg: "ᠪᠣᠣ ᠠᠮᠪᠠ ᠸᠠᡴᠠ.",
            verb_see: "ᡳᠨᡩᠠᡥᡡᠨ ᠪᠣᠣ ᠰᠠᠪᡠᠮᠪᡳ.",
            verb_read: "ᠵᡠᡳ ᠪᡳᡨᡥᡝ ᡥᡡᠯᠠᠮᠪᡳ.",
            verb_neg_see: "ᡳᠨᡩᠠᡥᡡᠨ ᠪᠣᠣ ᠰᠠᠪᡠᡵᠠᡴᡡ.",
            expected_script: WritingSystem::Mongolian,
        },
        WaveCase {
            code: "crh",
            cop_aff: "Эв буюк.",
            cop_neg: "Эв буюк дегиль.",
            verb_see: "Копек эвни кёре.",
            verb_read: "Бала китапны окъуй.",
            verb_neg_see: "Копек эвни кёрмей.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "cjs",
            cop_aff: "Эм улуғ.",
            cop_neg: "Эм улуғ эмес.",
            verb_see: "Адай эмни кӧрча.",
            verb_read: "Пала пичикти қығырча.",
            verb_neg_see: "Адай эмни кӧрбинча.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "kca",
            cop_aff: "Хот ўн.",
            cop_neg: "Хот ант ўн.",
            verb_see: "Амп хот вуӆ.",
            verb_read: "Няврэм нэпек ӆўӈатӆ.",
            verb_neg_see: "Амп хот ант вуӆ.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "mns",
            cop_aff: "Кол яныг.",
            cop_neg: "Кол ат яныг.",
            verb_see: "Амп кол ваги.",
            verb_read: "Няврам нэпак ловиньты.",
            verb_neg_see: "Амп кол ат ваги.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "sma",
            cop_aff: "Gåetie lea stoerre.",
            cop_neg: "Gåetie ij leah stoerre.",
            verb_see: "Bïenje vuajna gåetiem.",
            verb_read: "Maana låhka gærjam.",
            verb_neg_see: "Bïenje ij vööjnh gåetiem.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "smj",
            cop_aff: "Goahte le stuorra.",
            cop_neg: "Goahte ij la stuorra.",
            verb_see: "Bena vuajnná goadev.",
            verb_read: "Mánná låhkå girjev.",
            verb_neg_see: "Bena ij vuojne goadev.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "sms",
            cop_aff: "Põrtt lij jõnn.",
            cop_neg: "Põrtt ij leäkku jõnn.",
            verb_see: "Piânnai vuäinn põõrt.",
            verb_read: "Päʹrnn lokk ǩeeʹrj.",
            verb_neg_see: "Piânnai ij vueiʹn põõrt.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "liv",
            cop_aff: "Kuodā um sūr.",
            cop_neg: "Kuodā äb ūo sūr.",
            verb_see: "Piņ nǟb kuodā.",
            verb_read: "Läpš lugūb rōntõ.",
            verb_neg_see: "Piņ äb nǟ kuodā.",
            expected_script: WritingSystem::Latin,
        },
    ];

    for &WaveCase {
        code,
        cop_aff,
        cop_neg,
        verb_see,
        verb_read,
        verb_neg_see,
        ref expected_script,
    } in cases
    {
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
        assert_eq!(
            translate_one("en", code, "The dog does not see the house."),
            verb_neg_see,
            "en -> {code} transitive negative see"
        );

        let neg_back = translate_one(code, "en", cop_neg);
        assert!(
            matches!(
                neg_back.as_str(),
                "The house is not big." | "House is not big."
            ),
            "{code} -> en copular negative round-trip was {neg_back:?}"
        );
        let neg_verb_back = translate_one(code, "en", verb_neg_see);
        assert!(
            matches!(
                neg_verb_back.as_str(),
                "The dog does not see the house." | "Dog does not see house."
            ),
            "{code} -> en verbal negative round-trip was {neg_verb_back:?}"
        );

        // One source analysis lowers to multiple targets (`en` and `zh`) without reparsing.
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

        let detected = store
            .detect_language(verb_see)
            .unwrap_or_else(|| panic!("expected detection for {verb_see:?} ({code})"));
        assert_eq!(
            detected.as_str(),
            code,
            "auto-detect failed for {code} on {verb_see:?}: got {:?}",
            detected
        );
        let record = catalog
            .languages
            .iter()
            .find(|r| r.code.as_str() == code)
            .unwrap_or_else(|| panic!("missing language record for {code}"));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(expected_script),
            "{code} writing system"
        );
    }

    // Mongolian script is shared (Traditional Mongolian, Manchu, Xibe, Oirat): the
    // graded fit discounts the script by the catalogue's claimants (FF-2), so
    // unmatched Mongolian text decides only where one language claims it.
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "ᠮᠣᠩᠭᠣᠯ ᠬᠡᠯᠡ ᠪᠢᠴᠢᠭ.";
    let script = WritingSystem::of(sample.chars().next().expect("non-empty sample"))
        .expect("the sample's script");
    let claimants: Vec<_> = catalog
        .languages
        .iter()
        .filter(|language| language.scripts.iter().any(|s| s.system == script))
        .map(|language| language.code.clone())
        .collect();
    assert_eq!(
        store.detect_language(sample),
        (claimants.len() == 1).then(|| claimants[0].clone()),
        "graded detection of {script:?} text {sample:?}, claimants {claimants:?}"
    );

    // Xibe `ᠸᠠᡴᠠ`, Crimean Tatar `дегиль`, and Shor `эмес` only negate nominal/adjectival
    // predicates, never finite verbs.
    assert!(SentenceAnalysis::read("ᡳᠨᡩᠠᡥᡡᠨ ᠪᠣᠣ ᠰᠠᠪᡠᠮᠪᡳ ᠸᠠᡴᠠ.", &tag("sjo")).is_err());
    assert!(SentenceAnalysis::read("Копек эвни кёре дегиль.", &tag("crh")).is_err());
    assert!(SentenceAnalysis::read("Адай эмни кӧрча эмес.", &tag("cjs")).is_err());

    // All 4 Uralic SVO additions handle past negative copular connegatives authentically.
    assert_eq!(
        translate_one("en", "sma", "The house was not big."),
        "Gåetie ij lam stoerre."
    );
    assert_eq!(
        translate_one("en", "smj", "The house was not big."),
        "Goahte ij lam stuorra."
    );
    assert_eq!(
        translate_one("en", "sms", "The house was not big."),
        "Põrtt ij leämma jõnn."
    );
    assert_eq!(
        translate_one("en", "liv", "The house was not big."),
        "Kuodā äb ūond sūr."
    );

    // Bare nominal predicates round-trip in all 5 new bare-predicate SOV languages.
    for &(code, nom_sent) in &[
        ("sjo", "ᠨᡳᠶᠠᠯᠮᠠ ᠵᡠᡳ."),
        ("crh", "Адам бала."),
        ("cjs", "Кижи пала."),
        ("kca", "Ху няврэм."),
        ("mns", "Хум няврам."),
    ] {
        assert_eq!(
            translate_one("en", code, "The man is a child."),
            nom_sent,
            "en -> {code} bare nominal predicate"
        );
        assert!(
            matches!(
                translate_one(code, "en", nom_sent).as_str(),
                "The man is a child." | "Man is child." | "The man is the child."
            ),
            "{code} -> en bare nominal round-trip failed for {nom_sent:?}"
        );
    }

    // Bare nominal predicates with a prenominal adjective on the predicate noun vs.
    // the subject noun must attach the adjective to the right head, and accusative-only
    // objects (`баланы`, `паланы`) must not be accepted as bare nominal predicates.
    assert_eq!(
        translate_one("crh", "en", "Адам буюк бала."),
        "Man is big child."
    );
    assert_eq!(
        translate_one("crh", "en", "Буюк адам бала."),
        "Big man is child."
    );
    assert_eq!(
        translate_one("en", "crh", "The man is a big child."),
        "Адам буюк бала."
    );
    assert!(
        SentenceAnalysis::read("Адам баланы.", &tag("crh")).is_err(),
        "Crimean Tatar accusative `баланы` must not be read as a bare nominal predicate"
    );
    assert!(
        SentenceAnalysis::read("Адам эвни.", &tag("crh")).is_err(),
        "Crimean Tatar accusative `эвни` must not be read as a bare nominal predicate"
    );
    assert!(
        SentenceAnalysis::read("Кижи паланы.", &tag("cjs")).is_err(),
        "Shor accusative `паланы` must not be read as a bare nominal predicate"
    );
}
