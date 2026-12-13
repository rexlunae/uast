use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

fn translate_one(from: &str, to: &str, sentence: &str) -> String {
    let from_tag = tag(from);
    let to_tag = tag(to);
    let analyzed = SentenceAnalysis::read(sentence, &from_tag)
        .unwrap_or_else(|e| panic!("read({from:?}, {sentence:?}) failed: {e}"));
    analyzed
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|e| panic!("realize({from:?} -> {to:?}, {sentence:?}) failed: {e}"))
}

#[test]
fn ablative_from_and_topic_about_transfer_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Ablative `uast:from` + `uast:come`: ONE English analysis lowers to all
    //    five targets with each language's governed case (`из + Gen`, `aus + Dat`,
    //    `de`, `el + Nom`).
    let en_comes = SentenceAnalysis::read("The dog comes from the house.", &en)
        .expect("reads en The dog comes from the house.");
    assert_eq!(
        en_comes.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака приходит из дома."
    );
    assert_eq!(
        en_comes.realize(&en, &de, &[]).expect("en->de"),
        "Der Hund kommt aus dem Haus."
    );
    assert_eq!(
        en_comes.realize(&en, &fr, &[]).expect("en->fr"),
        "Le chien vient de la maison."
    );
    assert_eq!(
        en_comes.realize(&en, &es, &[]).expect("en->es"),
        "El perro viene de la casa."
    );
    assert_eq!(
        en_comes.realize(&en, &eo, &[]).expect("en->eo"),
        "La hundo venas el la domo."
    );

    // Contractions `du`/`des` (fr) and `del` (es) on masculine/plural `from` obliques.
    assert_eq!(
        translate_one("en", "es", "The dog comes from the book."),
        "El perro viene del libro."
    );
    assert_eq!(
        translate_one("es", "en", "El perro viene del libro."),
        "The dog comes from the book."
    );
    assert_eq!(
        translate_one("en", "fr", "The dog comes from the book."),
        "Le chien vient du livre."
    );
    assert_eq!(
        translate_one("fr", "en", "Le chien vient du livre."),
        "The dog comes from the book."
    );
    assert_eq!(
        translate_one("en", "fr", "The dog comes from the houses."),
        "Le chien vient des maisons."
    );
    assert_eq!(
        translate_one("en", "fr", "The dog comes from the man."),
        "Le chien vient de l'homme."
    );

    // Reverse from Russian genitive `из дома` and German dative `aus dem Haus`.
    let ru_comes = SentenceAnalysis::read("Собака приходит из дома.", &ru)
        .expect("reads ru Собака приходит из дома.");
    assert_eq!(
        ru_comes.realize(&ru, &en, &[]).expect("ru->en"),
        "Dog comes from house."
    );
    assert_eq!(
        ru_comes.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Hundo venas el domo."
    );
    assert_eq!(
        translate_one("de", "ru", "Der Hund kommt aus dem Haus."),
        "Собака приходит из дома."
    );
    assert_eq!(
        translate_one("de", "en", "Der Hund kam aus dem Haus."),
        "The dog came from the house."
    );

    // Honest disambiguation: French/Spanish `de` on `parler`/`hablar` is NOT
    // misread as ablative `from`.
    assert!(
        SentenceAnalysis::read("Le chien parle de la maison.", &fr)
            .expect("reads fr")
            .realize(&fr, &en, &[])
            .is_err()
    );

    // 2. Topic `uast:about` + `uast:speak` (Russian prepositional `о + Loc`,
    //    German accusative `über + Acc`, Spanish `sobre`, Esperanto `pri + Nom`).
    let en_speaks = SentenceAnalysis::read("The child speaks about the book.", &en)
        .expect("reads en The child speaks about the book.");
    assert_eq!(
        en_speaks.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок говорит о книге."
    );
    assert_eq!(
        en_speaks.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind spricht über das Buch."
    );
    assert_eq!(
        en_speaks.realize(&en, &es, &[]).expect("en->es"),
        "El niño habla sobre el libro."
    );
    assert_eq!(
        en_speaks.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano parolas pri la libro."
    );
    // French has no dedicated single-word `uast:about` preposition, so en->fr
    // refuses honestly instead of conflating with `sur` (`on`) or `de`.
    assert!(en_speaks.realize(&en, &fr, &[]).is_err());

    // Multi-oblique clause combining comitative `with` + topic `about`.
    let en_with_about =
        SentenceAnalysis::read("The child speaks with the man about the book.", &en)
            .expect("reads en with+about");
    assert_eq!(
        en_with_about.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок говорит с человеком о книге."
    );
    assert_eq!(
        en_with_about.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind spricht mit dem Mann über das Buch."
    );
    assert_eq!(
        en_with_about.realize(&en, &es, &[]).expect("en->es"),
        "El niño habla con el hombre sobre el libro."
    );
    assert_eq!(
        en_with_about.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano parolas kun la viro pri la libro."
    );

    // Reverse from Russian `о книге` (Locative) and German `über das Buch` (Accusative).
    let ru_speaks = SentenceAnalysis::read("Ребёнок говорит о книге.", &ru)
        .expect("reads ru Ребёнок говорит о книге.");
    assert_eq!(
        ru_speaks.realize(&ru, &en, &[]).expect("ru->en"),
        "Child speaks about book."
    );
    assert_eq!(
        ru_speaks.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Infano parolas pri libro."
    );
    assert_eq!(
        translate_one("de", "ru", "Das Kind spricht über das Buch."),
        "Ребёнок говорит о книге."
    );
    assert_eq!(
        translate_one("es", "en", "El niño habla sobre el libro."),
        "The child speaks about the book."
    );
    assert_eq!(
        translate_one("eo", "de", "La infano parolas pri la libro."),
        "Das Kind spricht über das Buch."
    );

    // Spatial `sobre` (`El gato está sobre el libro.`) and dative spatial `über`
    // (`Das Kind ist über dem Hund.`) must never be mislabeled as speech topic
    // `uast:about`.
    assert_eq!(
        translate_one("es", "en", "El gato está sobre el libro."),
        "The cat is on the book."
    );
    let de_spatial_over = SentenceAnalysis::read("Das Kind ist über dem Hund.", &de)
        .expect("German dative spatial über must be admissible");
    assert!(
        de_spatial_over.analysis.words.iter().all(|w| {
            w.concept
                .as_ref()
                .is_none_or(|c| c.as_str() != "uast:about")
        }),
        "spatial dative über must not carry uast:about: {:?}",
        de_spatial_over.analysis.words
    );
}

#[test]
fn wave21_world_languages_bring_builtin_profiles_to_210() {
    let en = tag("en");
    let zh = tag("zh");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 210,
        "expected at least 210 built-in languages"
    );

    let catalog = Catalog::builtin();
    let store = PackStore::with_builtins();
    let cases: &[(&str, &str, &str, &str, &str, WritingSystem)] = &[
        (
            "cop",
            "Ⲡⲓ ⲏⲓ ⲛⲓϣϯ ⲡⲉ.",
            "Ⲡⲓ ⲏⲓ ⲛⲓϣϯ ⲁⲛ ⲡⲉ.",
            "Ⲡⲓ ⲟⲩϩⲟⲣ ⲛⲁⲩ ⲡⲓ ⲏⲓ.",
            "Ⲡⲓ ⲁⲗⲟⲩ ⲱϣ ⲡⲓ ϫⲱⲙ.",
            WritingSystem::Coptic,
        ),
        (
            "vai",
            "ꗬꘋ ꖃ ꕑꕌ.",
            "ꗬꘋ ꕮꖃ ꕑꕌ.",
            "ꖕꖨ ꗬꘋ ꗟ.",
            "ꗋꘋ ꗷꗞ ꕪꕟꘋ.",
            WritingSystem::Vai,
        ),
        (
            "arn",
            "Ruka fütra.",
            "Ruka fütra ngelay.",
            "Trewa pefi ruka.",
            "Pichiche chillkatufi chillka.",
            WritingSystem::Latin,
        ),
        (
            "nds",
            "Dat Huus is groot.",
            "Dat Huus is nich groot.",
            "De Hund süht dat Huus.",
            "Dat Kind leest dat Book.",
            WritingSystem::Latin,
        ),
        (
            "gsw",
            "Ds Huus isch gross.",
            "Ds Huus isch nid gross.",
            "Dr Hund gseht ds Huus.",
            "Ds Chind list ds Buech.",
            WritingSystem::Latin,
        ),
        (
            "pcd",
            "El moaison est grande.",
            "El moaison est point grande.",
            "Ech quien voét el moaison.",
            "Ech éfant lit ech live.",
            WritingSystem::Latin,
        ),
        (
            "frp",
            "La mêson est granda.",
            "La mêson est pas granda.",
            "Lo chin vêt la mêson.",
            "Lo enfant liét lo lévro.",
            WritingSystem::Latin,
        ),
        (
            "krc",
            "Юй уллу.",
            "Юй уллу тюйюлдю.",
            "Ит юйню кёреди.",
            "Сабий китабны окъуйду.",
            WritingSystem::Cyrillic,
        ),
        (
            "kum",
            "Уьй уллу.",
            "Уьй уллу тюгюл.",
            "Ит уьйню гёре.",
            "Яш китапны охуй.",
            WritingSystem::Cyrillic,
        ),
        (
            "nog",
            "Уьй уьйкен.",
            "Уьй уьйкен тувыл.",
            "Ийт уьйди коьреди.",
            "Бала китапти окыйды.",
            WritingSystem::Cyrillic,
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
            .find(|lang| lang.code.as_str() == code)
            .unwrap_or_else(|| panic!("missing catalog record for {code}"));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(expected_script),
            "script mismatch for {code}"
        );
    }

    // Post-verbal negation in Low German, Swiss German, and Arpitan.
    assert_eq!(
        translate_one("en", "nds", "The dog does not see the house."),
        "De Hund süht dat Huus nich."
    );
    assert_eq!(
        translate_one("en", "gsw", "The dog does not see the house."),
        "Dr Hund gseht ds Huus nid."
    );
    assert_eq!(
        translate_one("en", "frp", "The dog does not see the house."),
        "Lo chin vêt pas la mêson."
    );
    // Coptic nominal negation `Ⲡⲓ ⲏⲓ ⲛⲓϣϯ ⲁⲛ ⲡⲉ.` round-trips cleanly.
    assert_eq!(
        translate_one("cop", "en", "Ⲡⲓ ⲏⲓ ⲛⲓϣϯ ⲁⲛ ⲡⲉ."),
        "The house is not big."
    );
    // Case-inflected SOV with omitted subject (`Юйню кёреди.` in Karachay-Balkar):
    // accusative `юйню` must be assigned `Obj`, never `Nsubj`.
    let krc_obj_only = SentenceAnalysis::read("Юйню кёреди.", &tag("krc"))
        .expect("reads subjectless Karachay-Balkar accusative object");
    assert_eq!(
        krc_obj_only.analysis.words[0].relation.relation,
        uast_core::UniversalRelation::Obj,
        "accusative юйню must be Obj, not Nsubj: {:?}",
        krc_obj_only.analysis.words
    );
}
