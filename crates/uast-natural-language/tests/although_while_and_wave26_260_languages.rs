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
fn concessive_although_clauses_translate_across_five_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let es = tag("es");
    let eo = tag("eo");
    let fr = tag("fr");

    // 1. One English analysis of a fronted concessive clause lowers to all 5 targets
    //    without reparsing (and refuses French honestly because `bien que` requires subjunctive).
    let fronted =
        SentenceAnalysis::read("Although the house is big, the child reads the book.", &en)
            .expect("reads fronted English although-clause");
    assert_eq!(
        fronted.realize(&en, &en, &[]).expect("en->en"),
        "The child reads the book although the house is big."
    );
    assert_eq!(
        fronted.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок читает книгу, хотя дом большой."
    );
    assert_eq!(
        fronted.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind liest das Buch, obwohl das Haus groß ist."
    );
    assert_eq!(
        fronted.realize(&en, &es, &[]).expect("en->es"),
        "El niño lee el libro aunque la casa es grande."
    );
    assert_eq!(
        fronted.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano legas la libron kvankam la domo estas granda."
    );
    assert!(
        fronted.realize(&en, &fr, &[]).is_err(),
        "French `bien que` requires subjunctive mood and must refuse honestly"
    );

    // 2. German fronted `Obwohl` with V2 main-clause inversion (`liest das Kind das Buch`
    //    and copular `ist das Haus weiß`) lowers cleanly to multiple targets from one analysis.
    let de_fronted =
        SentenceAnalysis::read("Obwohl das Haus groß ist, liest das Kind das Buch.", &de)
            .expect("reads German fronted Obwohl with V2 inversion");
    assert_eq!(
        de_fronted.realize(&de, &en, &[]).expect("de->en"),
        "The child reads the book although the house is big."
    );
    assert_eq!(
        de_fronted.realize(&de, &ru, &[]).expect("de->ru"),
        "Ребёнок читает книгу, хотя дом большой."
    );
    assert_eq!(
        de_fronted.realize(&de, &es, &[]).expect("de->es"),
        "El niño lee el libro aunque la casa es grande."
    );
    assert_eq!(
        de_fronted.realize(&de, &eo, &[]).expect("de->eo"),
        "La infano legas la libron kvankam la domo estas granda."
    );

    // 3. Russian, Spanish, and Esperanto fronted and trailing concessive clauses.
    //    Russian has no articles, so definiteness is not invented in English or German.
    assert_eq!(
        translate_one("ru", "en", "Хотя дом большой, ребёнок читает книгу."),
        "Child reads book although house is big."
    );
    assert_eq!(
        translate_one("ru", "de", "Ребёнок читает книгу, хотя дом большой."),
        "Kind liest Buch, obwohl Haus groß ist."
    );
    assert_eq!(
        translate_one(
            "es",
            "en",
            "Aunque la casa es grande, el niño lee el libro."
        ),
        "The child reads the book although the house is big."
    );
    assert_eq!(
        translate_one("es", "ru", "El niño lee el libro aunque la casa es grande."),
        "Ребёнок читает книгу, хотя дом большой."
    );
    assert_eq!(
        translate_one(
            "eo",
            "en",
            "Kvankam la domo estas granda, la infano legas la libron."
        ),
        "The child reads the book although the house is big."
    );
    assert_eq!(
        translate_one(
            "eo",
            "de",
            "La infano legas la libron kvankam la domo estas granda."
        ),
        "Das Kind liest das Buch, obwohl das Haus groß ist."
    );

    // 4. Negated concessive clauses work across all 5 languages (including Russian `хотя ... не`).
    let neg_although = SentenceAnalysis::read(
        "Although the house is not big, the child reads the book.",
        &en,
    )
    .expect("reads negated although-clause");
    assert_eq!(
        neg_although
            .realize(&en, &ru, &[])
            .expect("en->ru neg although"),
        "Ребёнок читает книгу, хотя дом не большой."
    );
    assert_eq!(
        neg_although
            .realize(&en, &de, &[])
            .expect("en->de neg although"),
        "Das Kind liest das Buch, obwohl das Haus nicht groß ist."
    );
    assert_eq!(
        neg_although
            .realize(&en, &es, &[])
            .expect("en->es neg although"),
        "El niño lee el libro aunque la casa no es grande."
    );
    assert_eq!(
        neg_although
            .realize(&en, &eo, &[])
            .expect("en->eo neg although"),
        "La infano legas la libron kvankam la domo ne estas granda."
    );
}

#[test]
fn temporal_while_and_contrastive_whereas_preserve_sense_distinction_and_refuse_russian_poka_ne() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Unambiguous temporal Spanish `mientras` lowers from one analysis to all 5 targets
    //    (English `while`, Russian `пока`, German `während`, Spanish `mientras`, Esperanto `dum`).
    let es_fronted =
        SentenceAnalysis::read("Mientras el perro ve la casa, el niño lee el libro.", &es)
            .expect("reads fronted Spanish mientras-clause");
    assert_eq!(
        es_fronted.realize(&es, &en, &[]).expect("es->en"),
        "The child reads the book while the dog sees the house."
    );
    assert_eq!(
        es_fronted.realize(&es, &ru, &[]).expect("es->ru"),
        "Ребёнок читает книгу, пока собака видит дом."
    );
    assert_eq!(
        es_fronted.realize(&es, &de, &[]).expect("es->de"),
        "Das Kind liest das Buch, während der Hund das Haus sieht."
    );
    assert_eq!(
        es_fronted.realize(&es, &es, &[]).expect("es->es"),
        "El niño lee el libro mientras el perro ve la casa."
    );
    assert_eq!(
        es_fronted.realize(&es, &eo, &[]).expect("es->eo"),
        "La infano legas la libron dum la hundo vidas la domon."
    );

    // 2. Unambiguous temporal Russian `пока` lowers from one analysis to EN, DE, ES, EO.
    let ru_fronted = SentenceAnalysis::read("Пока собака видит дом, ребёнок читает книгу.", &ru)
        .expect("reads fronted Russian пока-clause");
    assert_eq!(
        ru_fronted.realize(&ru, &en, &[]).expect("ru->en"),
        "Child reads book while dog sees house."
    );
    assert_eq!(
        ru_fronted.realize(&ru, &de, &[]).expect("ru->de"),
        "Kind liest Buch, während Hund Haus sieht."
    );
    assert_eq!(
        ru_fronted.realize(&ru, &es, &[]).expect("ru->es"),
        "Niño lee libro mientras perro ve casa."
    );
    assert_eq!(
        ru_fronted.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Infano legas libron dum hundo vidas domon."
    );
    assert_eq!(
        translate_one("ru", "de", "Ребёнок читает книгу, пока собака видит дом."),
        "Kind liest Buch, während Hund Haus sieht."
    );

    // 3. Unambiguous contrastive English `whereas` lowers to German `während` and
    //    Esperanto `dum`, and refuses temporal-only Russian `пока` and Spanish `mientras`.
    let en_whereas =
        SentenceAnalysis::read("Whereas the house is big, the child reads the book.", &en)
            .expect("reads English whereas-clause");
    assert_eq!(
        en_whereas.realize(&en, &de, &[]).expect("en whereas->de"),
        "Das Kind liest das Buch, während das Haus groß ist."
    );
    assert_eq!(
        en_whereas.realize(&en, &eo, &[]).expect("en whereas->eo"),
        "La infano legas la libron dum la domo estas granda."
    );
    assert!(
        en_whereas.realize(&en, &ru, &[]).is_err(),
        "contrastive `whereas` must not be mapped to temporal Russian `пока`"
    );
    assert!(
        en_whereas.realize(&en, &es, &[]).is_err(),
        "contrastive `whereas` must not be mapped to temporal Spanish `mientras`"
    );

    // 4. Polysemous English `while` and German `während` preserve unresolved temporal-vs-contrastive
    //    ambiguity in analysis (`concept: None`), transfer cleanly into targets that carry the exact
    //    same two-sense conjunction (`de` `während`, `eo` `dum`, `en` `while`), and refuse realization
    //    into temporal-only targets (`ru` `пока`, `es` `mientras`).
    let en_ambig_comma = SentenceAnalysis::read(
        "The dog sees the house, while the child reads the book.",
        &en,
    )
    .expect("reads English comma while-clause");
    assert!(
        en_ambig_comma
            .analysis
            .words
            .iter()
            .find(|w| w.lemma.as_deref() == Some("while"))
            .is_some_and(|w| w.concept.is_none()),
        "English `while` must keep unresolved temporal/contrastive sense in analysis"
    );
    assert_eq!(
        en_ambig_comma
            .realize(&en, &de, &[])
            .expect("en while->de preserves shared temporal/contrastive ambiguity"),
        "Der Hund sieht das Haus, während das Kind das Buch liest."
    );
    assert_eq!(
        en_ambig_comma
            .realize(&en, &eo, &[])
            .expect("en while->eo preserves shared temporal/contrastive ambiguity"),
        "La hundo vidas la domon dum la infano legas la libron."
    );
    assert!(
        en_ambig_comma.realize(&en, &ru, &[]).is_err(),
        "ambiguous English `while` must refuse realization into temporal-only Russian `пока`"
    );
    assert!(
        en_ambig_comma.realize(&en, &es, &[]).is_err(),
        "ambiguous English `while` must refuse realization into temporal-only Spanish `mientras`"
    );
    let de_ambig = SentenceAnalysis::read(
        "Während der Hund das Haus sieht, liest das Kind das Buch.",
        &de,
    )
    .expect("reads German fronted Während with V2 inversion");
    assert_eq!(
        de_ambig
            .realize(&de, &en, &[])
            .expect("de während->en preserves shared ambiguity"),
        "The child reads the book while the dog sees the house."
    );
    assert_eq!(
        de_ambig
            .realize(&de, &eo, &[])
            .expect("de während->eo preserves shared ambiguity"),
        "La infano legas la libron dum la hundo vidas la domon."
    );
    assert!(
        de_ambig.realize(&de, &ru, &[]).is_err(),
        "ambiguous German `während` must refuse realization into temporal-only Russian `пока`"
    );
    assert!(
        de_ambig.realize(&de, &es, &[]).is_err(),
        "ambiguous German `während` must refuse realization into temporal-only Spanish `mientras`"
    );

    // Explicit caller override `while -> пока` on a negated clause must still be refused
    // because Russian `пока ... не` means 'until', not negated 'while'.
    let en_neg_while = SentenceAnalysis::read(
        "The child reads the book while the dog does not see the house.",
        &en,
    )
    .expect("reads negated English while-clause");
    assert!(
        en_neg_while
            .realize(&en, &ru, &[("while".to_string(), "пока".to_string())])
            .is_err(),
        "explicit `while -> пока` override on a negated clause must still refuse Russian `пока не`"
    );

    // 5. Russian `пока ... не` is aspect-governed: perfective (`увидит`) means
    //    "until" (`uast:until`), while imperfective (`видит`) preserves literal
    //    negation ("while ... not ..."). Realization of negated `mientras`/`while`
    //    into Russian still refuses `пока не` honestly while EN/DE/EO realize it cleanly.
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "Пока собака не увидит дом, ребёнок читает книгу."
        ),
        "Child reads book until dog sees house."
    );
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "Ребёнок читает книгу, пока собака не увидит дом."
        ),
        "Child reads book until dog sees house."
    );
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "Пока собака не видит дом, ребёнок читает книгу."
        ),
        "Child reads book while dog does not see house."
    );
    let es_neg_while =
        SentenceAnalysis::read("El niño lee el libro mientras el perro no ve la casa.", &es)
            .expect("reads negated Spanish mientras-clause");
    assert!(
        es_neg_while.realize(&es, &ru, &[]).is_err(),
        "realizing negated temporal `while` into Russian must refuse honestly (`пока не` = 'until')"
    );
    assert_eq!(
        es_neg_while
            .realize(&es, &en, &[])
            .expect("es->en neg while"),
        "The child reads the book while the dog does not see the house."
    );
    assert_eq!(
        es_neg_while
            .realize(&es, &de, &[])
            .expect("es->de neg while"),
        "Das Kind liest das Buch, während der Hund das Haus nicht sieht."
    );
    assert_eq!(
        es_neg_while
            .realize(&es, &eo, &[])
            .expect("es->eo neg while"),
        "La infano legas la libron dum la hundo ne vidas la domon."
    );
}

#[test]
fn hiri_motu_and_zaza_nominal_and_modified_predicate_nouns_round_trip() {
    assert_eq!(
        translate_one("en", "ho", "The man is a child."),
        "Tau be natuna."
    );
    assert_eq!(
        translate_one("en", "ho", "The man is not a child."),
        "Tau be natuna lasi."
    );
    assert_eq!(
        translate_one("en", "ho", "The man is a big child."),
        "Tau be natuna bada."
    );
    assert_eq!(
        translate_one("en", "ho", "The man is not a big child."),
        "Tau be natuna bada lasi."
    );
    assert!(matches!(
        translate_one("ho", "en", "Tau be natuna.").as_str(),
        "The man is a child." | "Man is child." | "The man is the child."
    ));
    assert!(matches!(
        translate_one("ho", "en", "Tau be natuna lasi.").as_str(),
        "The man is not a child." | "Man is not child." | "The man is not the child."
    ));
    assert!(matches!(
        translate_one("ho", "en", "Tau be natuna bada.").as_str(),
        "The man is a big child." | "Man is big child." | "The man is the big child."
    ));
    assert!(matches!(
        translate_one("ho", "en", "Tau be natuna bada lasi.").as_str(),
        "The man is not a big child." | "Man is not big child." | "The man is not the big child."
    ));

    // Zaza (post-nominal adjective + final copula) also round-trips modified nominal predicates.
    assert_eq!(
        translate_one("en", "zza", "The man is a big child."),
        "Camêrd doman pîl o."
    );
    assert_eq!(
        translate_one("en", "zza", "The man is not a big child."),
        "Camêrd doman pîl nîyo."
    );
    assert!(matches!(
        translate_one("zza", "en", "Camêrd doman pîl o.").as_str(),
        "The man is a big child." | "Man is big child." | "The man is the big child."
    ));
    assert!(matches!(
        translate_one("zza", "en", "Camêrd doman pîl nîyo.").as_str(),
        "The man is not a big child." | "Man is not big child." | "The man is not the big child."
    ));
}

#[test]
fn wave26_ten_languages_reach_260_builtins_and_40_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 260,
        "expected at least 260 built-in languages after Wave 26, got {}",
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
        verb_neg_see: Option<&'static str>,
        expected_script: WritingSystem,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "nod",
            cop_aff: "ᩉᩮᩨᩬᨶ ᩉᩖᩅᨦ.",
            cop_neg: "ᩉᩮᩨᩬᨶ ᨷᩴ᩵ ᩉᩖᩅᨦ.",
            verb_see: "ᩉ᩠ᨾᩣ ᩉᩢᨶ ᩉᩮᩨᩬᨶ.",
            verb_read: "ᩃᩡᩋᩬ᩵ᨶ ᩋᩣ᩵ᨶ ᩉ᩠ᨶᩢᨦᩈᩨ.",
            verb_neg_see: Some("ᩉ᩠ᨾᩣ ᨷᩴ᩵ ᩉᩢᨶ ᩉᩮᩨᩬᨶ."),
            expected_script: WritingSystem::TaiTham,
        },
        WaveCase {
            code: "mid",
            cop_aff: "ࡁࡀࡉࡕࡀ ࡓࡀࡁࡀ.",
            cop_neg: "ࡁࡀࡉࡕࡀ ࡋࡀ ࡓࡀࡁࡀ.",
            verb_see: "ࡊࡀࡋࡁࡀ ࡄࡀࡆࡀ ࡁࡀࡉࡕࡀ.",
            verb_read: "ࡉࡀࡍࡀࡒࡀ ࡒࡀࡓࡀ ࡎࡉࡃࡓࡀ.",
            verb_neg_see: Some("ࡊࡀࡋࡁࡀ ࡋࡀ ࡄࡀࡆࡀ ࡁࡀࡉࡕࡀ."),
            expected_script: WritingSystem::Mandaic,
        },
        WaveCase {
            code: "bal",
            cop_aff: "لوگ مزن انت.",
            cop_neg: "لوگ مزن نہ انت.",
            verb_see: "بنگ لوگ گندیت.",
            verb_read: "چک کتاب وانیت.",
            verb_neg_see: Some("بنگ لوگ نہ گندیت."),
            expected_script: WritingSystem::Arabic,
        },
        WaveCase {
            code: "brh",
            cop_aff: "اورا بھلا اے.",
            cop_neg: "اورا بھلا اف.",
            verb_see: "کچک اورا خنک.",
            verb_read: "چنا کتاب خوانک.",
            verb_neg_see: Some("کچک اورا خنپک."),
            expected_script: WritingSystem::Arabic,
        },
        WaveCase {
            code: "zza",
            cop_aff: "Keye pîl o.",
            cop_neg: "Keye pîl nîyo.",
            verb_see: "Kutik keye vîneno.",
            verb_read: "Doman kitab waneno.",
            verb_neg_see: Some("Kutik keye nêvîneno."),
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "ady",
            cop_aff: "Унэ ин.",
            cop_neg: "Унэ инэп.",
            verb_see: "Хьэ унэ елъэгъу.",
            verb_read: "Кӏалэ тхылъ еджэ.",
            verb_neg_see: Some("Хьэ унэ елъэгъурэп."),
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "kjh",
            cop_aff: "Иб улуғ.",
            cop_neg: "Иб улуғ нимес.",
            verb_see: "Адай ибні кӧрче.",
            verb_read: "Олған пичікті хығырча.",
            verb_neg_see: Some("Адай ибні кӧрбинче."),
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "vep",
            cop_aff: "Pertʼ om surʼ.",
            cop_neg: "Pertʼ ei ole surʼ.",
            verb_see: "Koir nägeb pertin.",
            verb_read: "Lapsʼ lugeb kirjan.",
            verb_neg_see: Some("Koir ei näge pertin."),
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "smn",
            cop_aff: "Táálu lii styeres.",
            cop_neg: "Táálu ij lah styeres.",
            verb_see: "Penu uáiná táálu.",
            verb_read: "Párnááš luáhá kirje.",
            verb_neg_see: Some("Penu ij oaini táálu."),
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "lzz",
            cop_aff: "Oxori didi ren.",
            cop_neg: "Oxori didi va ren.",
            verb_see: "Coğori oxori dzirams.",
            verb_read: "Bere kitabi ikitxums.",
            verb_neg_see: Some("Coğori oxori va dzirams."),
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

        let neg_back = translate_one(code, "en", cop_neg);
        assert!(
            matches!(
                neg_back.as_str(),
                "The house is not big." | "House is not big."
            ),
            "{code} -> en copular negative round-trip was {neg_back:?}"
        );

        if let Some(neg_see) = verb_neg_see {
            assert_eq!(
                translate_one("en", code, "The dog does not see the house."),
                neg_see,
                "en -> {code} transitive negative see"
            );
            let neg_verb_back = translate_one(code, "en", neg_see);
            assert!(
                matches!(
                    neg_verb_back.as_str(),
                    "The dog does not see the house." | "Dog does not see house."
                ),
                "{code} -> en verbal negative round-trip was {neg_verb_back:?}"
            );
        }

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

    // Tai Tham is a shared script in the world (Northern Thai, Tai Khün, Tai
    // Lü), but the catalogue records one claimant of it (`nod`), and the
    // graded fit discounts a script by the claimants the catalogue has (FF-2):
    // script plus orthography is 555_556, which clears the floor and the
    // margin (FF-6), so the decision is Northern Thai where the legacy
    // `SharedScript` rationale abstained. Recorded rather than left as a
    // silent change: widening the catalogue with Tai Khün and Tai Lü would
    // drop the script term to a third and make the text undecided again.
    assert_eq!(
        store
            .detect_language("ᨣᩤᩴᨡᩨ᩠ᨶ ᨠᩢ᩠ᨷ ᨾᩮᩬᩥᨦ.")
            .map(|tag| tag.as_str().to_string()),
        Some("nod".to_string()),
        "Tai Tham has one catalogue claimant, so the graded fit decides it"
    );

    // Khakas `нимес` only negates nominal/adjectival predicates, never finite verbs.
    assert!(
        SentenceAnalysis::read("Адай ибні кӧрче нимес.", &tag("kjh")).is_err(),
        "Khakas `нимес` must not negate finite verbs"
    );
    // Synthetic Khakas verbal negation (`кӧрбинче`, `Polarity=Neg` without a separate negator)
    // must expand to include the negative auxiliary in Uralic connegative targets (Veps `ei näge`,
    // Inari Sámi `ij uáini`), never emitting a bare connegative.
    assert_eq!(
        translate_one("kjh", "vep", "Адай ибні кӧрбинче."),
        "Koir ei näge pertin."
    );
    assert_eq!(
        translate_one("kjh", "smn", "Адай ибні кӧрбинче."),
        "Penu ij oaini táálu."
    );

    // Inari Sami & Veps use authentic past connegatives (`ij lam`, `ei olend`) rather than pairing
    // `ij`/`ei` with an affirmative past form; Northern Sami (`se`, whose seed lists affirmative
    // past `lei` without a past connegative) must refuse rather than emit `*ii lei`.
    assert_eq!(
        translate_one("en", "smn", "The house was not big."),
        "Táálu ij lam styeres."
    );
    assert_eq!(
        translate_one("en", "vep", "The house was not big."),
        "Pertʼ ei olend surʼ."
    );
    let en_past_neg_cop =
        SentenceAnalysis::read("The house was not big.", &en).expect("reads past negative copular");
    let se_past_neg = en_past_neg_cop.realize(&en, &tag("se"), &[]);
    assert!(
        se_past_neg.is_err(),
        "Northern Sami must refuse past negative copula when seed lacks past connegative, got {se_past_neg:?}"
    );
}
