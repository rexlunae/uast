use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn directional_motion_two_way_prepositions_and_whither_transfer_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Directional `The dog goes into the house.` from ONE semantic analysis
    //    assigns directional accusative in Russian (`в дом`), German (`in das
    //    Haus`), and Esperanto (`en la domon`), while static `The dog is in the
    //    house.` assigns locative/dative/nominative (`в доме`, `im Haus`, `en la domo`).
    let en_goes_into = SentenceAnalysis::read("The dog goes into the house.", &en)
        .expect("reads en The dog goes into the house.");
    assert_eq!(
        en_goes_into.realize(&en, &ru, &[]).unwrap(),
        "Собака идёт в дом."
    );
    assert_eq!(
        en_goes_into.realize(&en, &de, &[]).unwrap(),
        "Der Hund geht in das Haus."
    );
    assert_eq!(
        en_goes_into.realize(&en, &fr, &[]).unwrap(),
        "Le chien va dans la maison."
    );
    assert_eq!(
        en_goes_into.realize(&en, &eo, &[]).unwrap(),
        "La hundo iras en la domon."
    );
    // Spanish `a` expresses goal (`uast:to`), not entry (`uast:into`), so
    // `El perro va al hombre.` translates to `to` (never `into the man`).
    assert!(
        en_goes_into.realize(&en, &es, &[]).is_err(),
        "Spanish has no dedicated `uast:into` entry; must not conflate `into` with `a` (`to`)"
    );
    let en_goes_to = SentenceAnalysis::read("The dog goes to the house.", &en)
        .expect("reads en The dog goes to the house.");
    assert_eq!(
        en_goes_to.realize(&en, &es, &[]).unwrap(),
        "El perro va a la casa."
    );
    assert_eq!(
        en_goes_to.realize(&en, &ru, &[]).unwrap(),
        "Собака идёт к дому."
    );
    let es_to_man = SentenceAnalysis::read("El perro va al hombre.", &es)
        .expect("reads es El perro va al hombre.");
    assert_eq!(
        es_to_man.realize(&es, &en, &[]).unwrap(),
        "The dog goes to the man."
    );
    assert_eq!(
        es_to_man.realize(&es, &ru, &[]).unwrap(),
        "Собака идёт к человеку."
    );

    let en_is_in = SentenceAnalysis::read("The dog is in the house.", &en)
        .expect("reads en The dog is in the house.");
    assert_eq!(en_is_in.realize(&en, &ru, &[]).unwrap(), "Собака в доме.");
    assert_eq!(
        en_is_in.realize(&en, &de, &[]).unwrap(),
        "Der Hund ist im Haus."
    );
    assert_eq!(
        en_is_in.realize(&en, &eo, &[]).unwrap(),
        "La hundo estas en la domo."
    );

    // Past tense & feminine/plural Russian agreement (`шла`, `шли`, `идут`).
    let en_went_into = SentenceAnalysis::read("The dog went into the house.", &en)
        .expect("reads en The dog went into the house.");
    assert_eq!(
        en_went_into.realize(&en, &ru, &[]).unwrap(),
        "Собака шла в дом."
    );
    assert_eq!(
        en_went_into.realize(&en, &de, &[]).unwrap(),
        "Der Hund ging in das Haus."
    );
    assert_eq!(
        en_went_into.realize(&en, &eo, &[]).unwrap(),
        "La hundo iris en la domon."
    );

    // Control verb + directional motion (`wants to go into the house`) and
    // adjective-modified two-way prepositions (`в большой дом` vs `в большом доме`).
    let en_want_go = SentenceAnalysis::read("The child wants to go into the house.", &en)
        .expect("reads en The child wants to go into the house.");
    assert_eq!(
        en_want_go.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок хочет идти в дом."
    );
    assert_eq!(
        en_want_go.realize(&en, &de, &[]).unwrap(),
        "Das Kind will in das Haus gehen."
    );
    assert_eq!(
        en_want_go.realize(&en, &fr, &[]).unwrap(),
        "L'enfant veut aller dans la maison."
    );
    assert_eq!(
        en_want_go.realize(&en, &eo, &[]).unwrap(),
        "La infano volas iri en la domon."
    );

    assert_eq!(
        SentenceAnalysis::read("Собака идёт в большой дом.", &ru)
            .expect("reads ru Собака идёт в большой дом.")
            .realize(&ru, &en, &[])
            .unwrap(),
        "Dog goes into big house."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака в большом доме.", &ru)
            .expect("reads ru Собака в большом доме.")
            .realize(&ru, &en, &[])
            .unwrap(),
        "Dog is in big house."
    );
    assert_eq!(
        SentenceAnalysis::read("Ребёнок знает, что собака идёт в дом.", &ru)
            .expect("reads ru Ребёнок знает, что собака идёт в дом.")
            .realize(&ru, &de, &[])
            .unwrap(),
        "Kind weiß, dass Hund in Haus geht."
    );

    // 2. Directional `whither` (`Where does the dog go?` / `The child knows
    //    where the dog goes.`) lowers to dedicated directional `куда`/`wohin`/
    //    `adónde`/`kien` and falls back cleanly to `where`/`où`.
    let en_where_go = SentenceAnalysis::read("Where does the dog go?", &en)
        .expect("reads en Where does the dog go?");
    assert_eq!(
        en_where_go.realize(&en, &en, &[]).unwrap(),
        "Where does the dog go?"
    );
    assert_eq!(
        en_where_go.realize(&en, &ru, &[]).unwrap(),
        "Куда собака идёт?"
    );
    assert_eq!(
        en_where_go.realize(&en, &de, &[]).unwrap(),
        "Wohin geht der Hund?"
    );
    assert_eq!(
        en_where_go.realize(&en, &eo, &[]).unwrap(),
        "Kien la hundo iras?"
    );

    let en_knows_where_go = SentenceAnalysis::read("The child knows where the dog goes.", &en)
        .expect("reads en The child knows where the dog goes.");
    assert_eq!(
        en_knows_where_go.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, куда собака идёт."
    );
    assert_eq!(
        en_knows_where_go.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wohin der Hund geht."
    );
    assert_eq!(
        en_knows_where_go.realize(&en, &eo, &[]).unwrap(),
        "La infano scias kien la hundo iras."
    );

    // 3. Reverse parsing disambiguates directional (`uast:into`) vs static
    //    (`uast:in`) purely from Russian/German/Esperanto nominal case!
    let reverse_cases: &[(&str, &str, &str, &str)] = &[
        ("ru", "Собака идёт в дом.", "en", "Dog goes into house."),
        ("ru", "Собака идёт в дом.", "eo", "Hundo iras en domon."),
        ("ru", "Собака в доме.", "en", "Dog is in house."),
        ("ru", "Собака в доме.", "eo", "Hundo estas en domo."),
        (
            "de",
            "Der Hund geht in das Haus.",
            "en",
            "The dog goes into the house.",
        ),
        (
            "de",
            "Der Hund geht in das Haus.",
            "ru",
            "Собака идёт в дом.",
        ),
        (
            "de",
            "Der Hund geht in das Haus.",
            "eo",
            "La hundo iras en la domon.",
        ),
        (
            "de",
            "Der Hund ist im Haus.",
            "en",
            "The dog is in the house.",
        ),
        (
            "eo",
            "La hundo iras en la domon.",
            "en",
            "The dog goes into the house.",
        ),
        (
            "eo",
            "La hundo iras en la domon.",
            "ru",
            "Собака идёт в дом.",
        ),
        (
            "eo",
            "La hundo iras en la domon.",
            "de",
            "Der Hund geht in das Haus.",
        ),
        (
            "eo",
            "La hundo estas en la domo.",
            "en",
            "The dog is in the house.",
        ),
        (
            "fr",
            "Le chien va dans la maison.",
            "ru",
            "Собака идёт в дом.",
        ),
        ("es", "El perro va a la casa.", "ru", "Собака идёт к дому."),
        ("ru", "Куда идёт собака?", "en", "Where does dog go?"),
        ("ru", "Куда идёт собака?", "de", "Wohin geht Hund?"),
        ("de", "Wohin geht der Hund?", "en", "Where does the dog go?"),
        ("de", "Wohin geht der Hund?", "ru", "Куда собака идёт?"),
        ("eo", "Kien la hundo iras?", "de", "Wohin geht der Hund?"),
        // Explicit locative `kie` / `wo` on motion verbs MUST stay locative (`wo`/`где`),
        // never overwritten to directional `wohin`/`куда`!
        ("eo", "Kie la hundo iras?", "de", "Wo geht der Hund?"),
        ("de", "Wo geht der Hund?", "eo", "Kie la hundo iras?"),
        ("fr", "Où va le chien?", "de", "Wohin geht der Hund?"),
        ("es", "¿Adónde va el perro?", "de", "Wohin geht der Hund?"),
    ];

    for (from_code, source, to_code, expected) in reverse_cases {
        let from = tag(from_code);
        let to = tag(to_code);
        let analysis = SentenceAnalysis::read(source, &from)
            .unwrap_or_else(|err| panic!("failed to read {from_code} {source:?}: {err}"));
        let realized = analysis.realize(&from, &to, &[]).unwrap_or_else(|err| {
            panic!("failed to realize {from_code}->{to_code} {source:?}: {err}")
        });
        assert_eq!(realized, *expected, "{from_code}->{to_code} for {source:?}");
    }
}

#[test]
fn wave19_world_languages_bring_builtin_profiles_to_190() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 190,
        "expected at least 190 built-in languages"
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Santali (sat) — Munda Austroasiatic Ol Chiki-script SOV (25th world script!).
        ("sat", "The house is big.", "ᱚᱲᱟᱜ ᱢᱟᱨᱟᱝ.", "House is big."),
        (
            "sat",
            "The house is not big.",
            "ᱚᱲᱟᱜ ᱵᱟᱝ ᱢᱟᱨᱟᱝ.",
            "House is not big.",
        ),
        (
            "sat",
            "The dog sees the house.",
            "ᱥᱮᱛᱟ ᱚᱲᱟᱜ ᱧᱮᱞᱟ.",
            "Dog sees house.",
        ),
        // Standard Moroccan Tamazight (zgh) — Berber Tifinagh-script VSO (26th world script!).
        (
            "zgh",
            "The house is big.",
            "ⵜⴰⵎⵇⵇⵔⴰⵏⵜ ⵜⴰⴷⴷⴰⵔⵜ.",
            "House is big.",
        ),
        (
            "zgh",
            "The house is not big.",
            "ⵓⵔ ⵜⴰⵎⵇⵇⵔⴰⵏⵜ ⵜⴰⴷⴷⴰⵔⵜ.",
            "House is not big.",
        ),
        (
            "zgh",
            "The dog sees the house.",
            "ⵉⵥⵕⴰ ⴰⵢⴷⵉ ⵜⴰⴷⴷⴰⵔⵜ.",
            "Dog sees house.",
        ),
        // Tswana (tn) — Southern Bantu SVO with disjunctive subject concord `e`/`o` & `ga`.
        ("tn", "The house is big.", "Ntlo e kgolo.", "House is big."),
        (
            "tn",
            "The house is not big.",
            "Ntlo ga e kgolo.",
            "House is not big.",
        ),
        (
            "tn",
            "The dog sees the house.",
            "Ntša e bona ntlo.",
            "Dog sees house.",
        ),
        (
            "tn",
            "The child reads the book.",
            "Ngwana o bala buka.",
            "Child reads book.",
        ),
        // Southern Sotho (st) — Southern Bantu SVO with disjunctive subject concord `e`/`o` & `ha`.
        ("st", "The house is big.", "Ntlo e kholo.", "House is big."),
        (
            "st",
            "The house is not big.",
            "Ntlo ha e kholo.",
            "House is not big.",
        ),
        (
            "st",
            "The dog sees the house.",
            "Ntja e bona ntlo.",
            "Dog sees house.",
        ),
        (
            "st",
            "The child reads the book.",
            "Ngwana o bala buka.",
            "Child reads book.",
        ),
        // Venda (ve) — Southern Bantu SVO with disjunctive subject concord `i`/`u` & `ndi`/`asi`.
        (
            "ve",
            "The house is big.",
            "Nndu ndi khulwane.",
            "House is big.",
        ),
        (
            "ve",
            "The house is not big.",
            "Nndu asi khulwane.",
            "House is not big.",
        ),
        (
            "ve",
            "The dog sees the house.",
            "Mmbwa i vhona nndu.",
            "Dog sees house.",
        ),
        (
            "ve",
            "The child reads the book.",
            "Nwana u vhala bugu.",
            "Child reads book.",
        ),
        // Efik (efi) — Cross River Niger-Congo SVO with bare predicates & `idighe`.
        ("efi", "The house is big.", "Ufọk okpon.", "House is big."),
        (
            "efi",
            "The house is not big.",
            "Ufọk idighe okpon.",
            "House is not big.",
        ),
        (
            "efi",
            "The dog sees the house.",
            "Ebua okụt ufọk.",
            "Dog sees house.",
        ),
        // Mossi / Mooré (mos) — Gur Niger-Congo SVO with `yaa`/`ka` copula.
        (
            "mos",
            "The house is big.",
            "Roogo yaa bedr.",
            "House is big.",
        ),
        (
            "mos",
            "The house is not big.",
            "Roogo ka bedr.",
            "House is not big.",
        ),
        (
            "mos",
            "The dog sees the house.",
            "Baaga yãa roogo.",
            "Dog sees house.",
        ),
        // Fon (fon) — Gbe Niger-Congo SVO with bare predicates & `ma`.
        ("fon", "The house is big.", "Xwé kló.", "House is big."),
        (
            "fon",
            "The house is not big.",
            "Xwé ma kló.",
            "House is not big.",
        ),
        (
            "fon",
            "The dog sees the house.",
            "Avǔn mɔ xwé.",
            "Dog sees house.",
        ),
        // Buginese (bug) — South Sulawesi Austronesian SVO with bare predicates & `deq`.
        ("bug", "The house is big.", "Bola loppo.", "House is big."),
        (
            "bug",
            "The house is not big.",
            "Bola deq loppo.",
            "House is not big.",
        ),
        (
            "bug",
            "The dog sees the house.",
            "Asu mita bola.",
            "Dog sees house.",
        ),
        // Ligurian (lij) — Gallo-Italic Romance SVO with `o`/`a`, `é`, `no`.
        (
            "lij",
            "The house is big.",
            "A câ é grande.",
            "The house is big.",
        ),
        (
            "lij",
            "The house is not big.",
            "A câ no é grande.",
            "The house is not big.",
        ),
        (
            "lij",
            "The dog sees the house.",
            "O can vedde a câ.",
            "The dog sees the house.",
        ),
    ];

    for (code, en_source, target_expected, back_to_en_expected) in cases {
        let lang = tag(code);
        let en_analysis = SentenceAnalysis::read(en_source, &en)
            .unwrap_or_else(|err| panic!("failed to read en {en_source:?}: {err}"));
        let realized = en_analysis
            .realize(&en, &lang, &[])
            .unwrap_or_else(|err| panic!("failed to realize en->{code} for {en_source:?}: {err}"));
        assert_eq!(realized, *target_expected, "en->{code} for {en_source:?}");

        let target_analysis = SentenceAnalysis::read(&realized, &lang)
            .unwrap_or_else(|err| panic!("failed to read {code} {realized:?}: {err}"));
        let round_trip = target_analysis
            .realize(&lang, &en, &[])
            .unwrap_or_else(|err| panic!("failed to realize {code}->en for {realized:?}: {err}"));
        assert_eq!(
            round_trip, *back_to_en_expected,
            "{code}->en for {realized:?}"
        );
    }

    // Auto-detection for all 10 Wave-19 languages (including 25th & 26th world scripts:
    // Ol Chiki for Santali and Tifinagh for Tamazight!).
    let store = PackStore::with_builtins();
    for (expected_code, sample) in [
        ("sat", "ᱥᱮᱛᱟ ᱚᱲᱟᱜ ᱧᱮᱞᱟ."),
        ("zgh", "ⵉⵥⵕⴰ ⴰⵢⴷⵉ ⵜⴰⴷⴷⴰⵔⵜ."),
        ("tn", "Ntša e bona ntlo."),
        ("st", "Ntja e bona ntlo."),
        ("ve", "Mmbwa i vhona nndu."),
        ("efi", "Ebua okụt ufọk."),
        ("mos", "Baaga yãa roogo."),
        ("fon", "Avǔn mɔ xwé."),
        ("bug", "Asu mita bola."),
        ("lij", "O can vedde a câ."),
    ] {
        let detected = store
            .detect_language(sample)
            .unwrap_or_else(|| panic!("expected detection for {sample:?} ({expected_code})"));
        assert_eq!(
            detected.as_str(),
            expected_code,
            "expected {sample:?} to auto-detect as {expected_code}, got {:?}",
            detected
        );
    }
}
