use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn indirect_wh_clauses_transfer_across_english_russian_german_spanish_and_esperanto() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Single analysis of an English subject indirect `wh`-clause lowers to
    //    Russian (subordinate comma `, кто`), German (verb-final `, wer ... sieht`),
    //    Spanish (`sabe quién`), and Esperanto (`scias kiu`).
    let en_subj_who = SentenceAnalysis::read("The child knows who sees the house.", &en)
        .expect("reads en The child knows who sees the house.");
    assert_eq!(
        en_subj_who.realize(&en, &en, &[]).unwrap(),
        "The child knows who sees the house."
    );
    assert_eq!(
        en_subj_who.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, кто видит дом."
    );
    assert_eq!(
        en_subj_who.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wer das Haus sieht."
    );
    assert_eq!(
        en_subj_who.realize(&en, &es, &[]).unwrap(),
        "El niño sabe quién ve la casa."
    );
    assert_eq!(
        en_subj_who.realize(&en, &eo, &[]).unwrap(),
        "La infano scias kiu vidas la domon."
    );

    // 2. Single analysis of an English object indirect `wh`-clause (`what the dog sees`)
    //    must NOT insert `do`-support in English, places the German verb last,
    //    and lowers across all 5 languages from one semantic representation.
    let en_obj_what = SentenceAnalysis::read("The child knows what the dog sees.", &en)
        .expect("reads en The child knows what the dog sees.");
    assert_eq!(
        en_obj_what.realize(&en, &en, &[]).unwrap(),
        "The child knows what the dog sees."
    );
    assert_eq!(
        en_obj_what.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, что собака видит."
    );
    assert_eq!(
        en_obj_what.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, was der Hund sieht."
    );
    assert_eq!(
        en_obj_what.realize(&en, &es, &[]).unwrap(),
        "El niño sabe qué ve el perro."
    );
    assert_eq!(
        en_obj_what.realize(&en, &eo, &[]).unwrap(),
        "La infano scias kion la hundo vidas."
    );

    // 3. Copular and modal indirect `wh`-clauses (`ask who is big`, `ask what the dog can see`).
    let en_cop_who = SentenceAnalysis::read("The child asks who is big.", &en)
        .expect("reads en The child asks who is big.");
    assert_eq!(
        en_cop_who.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок спрашивает, кто большой."
    );
    assert_eq!(
        en_cop_who.realize(&en, &de, &[]).unwrap(),
        "Das Kind fragt, wer groß ist."
    );
    assert_eq!(
        en_cop_who.realize(&en, &es, &[]).unwrap(),
        "El niño pregunta quién es grande."
    );
    assert_eq!(
        en_cop_who.realize(&en, &eo, &[]).unwrap(),
        "La infano demandas kiu estas granda."
    );

    let en_modal_what = SentenceAnalysis::read("The child asks what the dog can see.", &en)
        .expect("reads en The child asks what the dog can see.");
    assert_eq!(
        en_modal_what.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок спрашивает, что собака может видеть."
    );
    assert_eq!(
        en_modal_what.realize(&en, &de, &[]).unwrap(),
        "Das Kind fragt, was der Hund sehen kann."
    );
    assert_eq!(
        en_modal_what.realize(&en, &eo, &[]).unwrap(),
        "La infano demandas kion la hundo povas vidi."
    );

    // 4. Case-governed indirect `wh`-clauses: accusative `who`, dative `help`,
    //    and Russian instrumental `управлять` (`кем`/`чем`).
    let en_help_who = SentenceAnalysis::read("The child knows who the dog helps.", &en)
        .expect("reads en The child knows who the dog helps.");
    assert_eq!(
        en_help_who.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, кому собака помогает."
    );
    assert_eq!(
        en_help_who.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wem der Hund hilft."
    );

    let en_manage_what = SentenceAnalysis::read("The child knows what the man manages.", &en)
        .expect("reads en The child knows what the man manages.");
    assert_eq!(
        en_manage_what.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, чем человек управляет."
    );

    // 5. Disambiguation of Russian `что` (`that` vs `what`), negated indirect `wh`-clauses,
    //    plural subjects, French subject `qui` vs honest refusal of French indirect `what` (`ce que`).
    let fr = tag("fr");
    assert_eq!(
        en_subj_who.realize(&en, &fr, &[]).unwrap(),
        "L'enfant sait qui voit la maison."
    );
    assert_eq!(
        en_cop_who.realize(&en, &fr, &[]).unwrap(),
        "L'enfant demande qui est grand."
    );
    assert_eq!(
        SentenceAnalysis::read("L'enfant sait qui voit la maison.", &fr)
            .expect("reads fr L'enfant sait qui voit la maison.")
            .realize(&fr, &en, &[])
            .unwrap(),
        "The child knows who sees the house."
    );
    assert!(
        en_obj_what.realize(&en, &fr, &[]).is_err(),
        "French indirect `what` requires `ce que`, not bare `que`, so it must be refused until `ce que` is modeled"
    );

    let en_neg_wh = SentenceAnalysis::read("The child knows what the dog does not see.", &en)
        .expect("reads en The child knows what the dog does not see.");
    assert_eq!(
        en_neg_wh.realize(&en, &en, &[]).unwrap(),
        "The child knows what the dog does not see."
    );
    assert_eq!(
        en_neg_wh.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, что собака не видит."
    );
    assert_eq!(
        en_neg_wh.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, was der Hund nicht sieht."
    );
    assert_eq!(
        en_neg_wh.realize(&en, &es, &[]).unwrap(),
        "El niño sabe qué no ve el perro."
    );

    let en_neg_subj_wh = SentenceAnalysis::read("The child knows who does not see the house.", &en)
        .expect("reads en The child knows who does not see the house.");
    assert_eq!(
        en_neg_subj_wh.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, кто не видит дом."
    );
    assert_eq!(
        en_neg_subj_wh.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wer das Haus nicht sieht."
    );
    assert_eq!(
        en_neg_subj_wh.realize(&en, &es, &[]).unwrap(),
        "El niño sabe quién no ve la casa."
    );

    let en_pl_wh = SentenceAnalysis::read("The child knows what the dogs see.", &en)
        .expect("reads en The child knows what the dogs see.");
    assert_eq!(
        en_pl_wh.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, что собаки видят."
    );
    assert_eq!(
        en_pl_wh.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, was die Hunde sehen."
    );

    // 6. Reverse parsing from Russian, German, Spanish, and Esperanto indirect `wh`-clauses.
    let reverse_cases: &[(&str, &str, &str, &str)] = &[
        (
            "ru",
            "Ребёнок знает, что собака видит дом.",
            "en",
            "Child knows that dog sees house.",
        ),
        (
            "ru",
            "Ребёнок знает, что дом большой.",
            "en",
            "Child knows that house is big.",
        ),
        (
            "ru",
            "Ребёнок знает, что собака смеётся.",
            "en",
            "Child knows that dog laughs.",
        ),
        (
            "ru",
            "Ребёнок знает, кто видит дом.",
            "en",
            "Child knows who sees house.",
        ),
        (
            "ru",
            "Ребёнок знает, что собака видит.",
            "en",
            "Child knows what dog sees.",
        ),
        (
            "ru",
            "Ребёнок знает, что видит собака.",
            "en",
            "Child knows what dog sees.",
        ),
        (
            "ru",
            "Ребёнок знает, что собака может видеть.",
            "en",
            "Child knows what dog can see.",
        ),
        (
            "ru",
            "Ребёнок знает, что собака не видит.",
            "en",
            "Child knows what dog does not see.",
        ),
        (
            "ru",
            "Ребёнок знает, кого видит собака.",
            "en",
            "Child knows who dog sees.",
        ),
        (
            "ru",
            "Ребёнок знает, кому помогает собака.",
            "de",
            "Kind weiß, wem Hund hilft.",
        ),
        (
            "ru",
            "Ребёнок знает, чем управляет человек.",
            "en",
            "Child knows what man manages.",
        ),
        (
            "ru",
            "Ребёнок спрашивает, кто большой.",
            "en",
            "Child asks who is big.",
        ),
        (
            "ru",
            "Ребёнок знает, кто видел дом.",
            "de",
            "Kind weiß, wer Haus sah.",
        ),
        (
            "de",
            "Das Kind weiß, wer das Haus sieht.",
            "ru",
            "Ребёнок знает, кто видит дом.",
        ),
        (
            "de",
            "Das Kind weiß, was der Hund sieht.",
            "en",
            "The child knows what the dog sees.",
        ),
        (
            "de",
            "Das Kind weiß, was die Hunde sehen.",
            "en",
            "The child knows what the dogs see.",
        ),
        (
            "de",
            "Das Kind weiß, was der Hund nicht sieht.",
            "en",
            "The child knows what the dog does not see.",
        ),
        (
            "de",
            "Das Kind weiß, wen der Hund sieht.",
            "ru",
            "Ребёнок знает, кого собака видит.",
        ),
        (
            "de",
            "Das Kind weiß, wem der Hund hilft.",
            "ru",
            "Ребёнок знает, кому собака помогает.",
        ),
        (
            "de",
            "Das Kind fragt, wer groß ist.",
            "en",
            "The child asks who is big.",
        ),
        (
            "de",
            "Das Kind fragt, was der Hund sehen kann.",
            "en",
            "The child asks what the dog can see.",
        ),
        (
            "es",
            "El niño sabe quién ve la casa.",
            "en",
            "The child knows who sees the house.",
        ),
        (
            "es",
            "El niño sabe qué ve el perro.",
            "en",
            "The child knows what the dog sees.",
        ),
        (
            "es",
            "El niño sabe a quién ve el perro.",
            "ru",
            "Ребёнок знает, кого собака видит.",
        ),
        (
            "eo",
            "La infano scias kiu vidas la domon.",
            "en",
            "The child knows who sees the house.",
        ),
        (
            "eo",
            "La infano scias kion la hundo vidas.",
            "de",
            "Das Kind weiß, was der Hund sieht.",
        ),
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
fn wave17_world_languages_bring_builtin_profiles_to_170() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 170,
        "expected at least 170 built-in languages, got {}",
        languages.len()
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Inuktitut (iu) — Eskimo-Aleut Canadian Aboriginal Syllabics SOV with synthetic negation & modalis objects.
        ("iu", "The house is big.", "ᐃᒡᓗ ᐊᖏᔪᖅ.", "House is big."),
        (
            "iu",
            "The house is not big.",
            "ᐃᒡᓗ ᐊᖏᙱᑦᑐᖅ.",
            "House is not big.",
        ),
        (
            "iu",
            "The dog sees the house.",
            "ᕿᒻᒥᖅ ᐃᒡᓗᒥᒃ ᑕᑯᔪᖅ.",
            "Dog sees house.",
        ),
        (
            "iu",
            "The dog does not see the house.",
            "ᕿᒻᒥᖅ ᐃᒡᓗᒥᒃ ᑕᑯᙱᑦᑐᖅ.",
            "Dog does not see house.",
        ),
        // Syriac (syr) — Semitic Syriac-script SVO with bare predicates & `ܠܐ`.
        ("syr", "The house is big.", "ܒܝܬܐ ܪܒܐ.", "House is big."),
        (
            "syr",
            "The house is not big.",
            "ܒܝܬܐ ܠܐ ܪܒܐ.",
            "House is not big.",
        ),
        (
            "syr",
            "The dog sees the house.",
            "ܟܠܒܐ ܚܙܐ ܒܝܬܐ.",
            "Dog sees house.",
        ),
        // Neapolitan (nap) — Italo-Dalmatian Romance SVO with `o`/`a`, `è`, `nun`.
        (
            "nap",
            "The house is big.",
            "A casa è grossa.",
            "The house is big.",
        ),
        (
            "nap",
            "The house is not big.",
            "A casa nun è grossa.",
            "The house is not big.",
        ),
        (
            "nap",
            "The dog sees the house.",
            "O cane vede a casa.",
            "The dog sees the house.",
        ),
        // Sranan Tongo (srn) — English-based Surinamese Creole SVO with `a` & `no`.
        (
            "srn",
            "The house is big.",
            "A oso bigi.",
            "The house is big.",
        ),
        (
            "srn",
            "The house is not big.",
            "A oso no bigi.",
            "The house is not big.",
        ),
        (
            "srn",
            "The dog sees the house.",
            "A dagu si a oso.",
            "The dog sees the house.",
        ),
        // Krio (kri) — Sierra Leonean Creole SVO with `di` & `no`.
        (
            "kri",
            "The house is big.",
            "Di os big.",
            "The house is big.",
        ),
        (
            "kri",
            "The house is not big.",
            "Di os no big.",
            "The house is not big.",
        ),
        (
            "kri",
            "The dog sees the house.",
            "Di dog si di os.",
            "The dog sees the house.",
        ),
        // Minangkabau (min) — Malayic Austronesian SVO with bare predicates & `indak`.
        ("min", "The house is big.", "Rumah gadang.", "House is big."),
        (
            "min",
            "The house is not big.",
            "Rumah indak gadang.",
            "House is not big.",
        ),
        (
            "min",
            "The dog sees the house.",
            "Anjiang maliek rumah.",
            "Dog sees house.",
        ),
        // Achinese / Acehnese (ace) — Chamic Austronesian SVO with bare predicates & `hana`.
        ("ace", "The house is big.", "Rumoh rayek.", "House is big."),
        (
            "ace",
            "The house is not big.",
            "Rumoh hana rayek.",
            "House is not big.",
        ),
        (
            "ace",
            "The dog sees the house.",
            "Asèë kalon rumoh.",
            "Dog sees house.",
        ),
        // Balinese (ban) — Malayo-Sumbawan Austronesian SVO with bare predicates & `sing`.
        ("ban", "The house is big.", "Umah gede.", "House is big."),
        (
            "ban",
            "The house is not big.",
            "Umah sing gede.",
            "House is not big.",
        ),
        (
            "ban",
            "The dog sees the house.",
            "Cicing ningalin umah.",
            "Dog sees house.",
        ),
        // Hiligaynon (hil) — Visayan Philippine Austronesian VSO with `ang`/`sang` & `indi`.
        (
            "hil",
            "The house is big.",
            "Daku ang balay.",
            "The house is big.",
        ),
        (
            "hil",
            "The house is not big.",
            "Indi daku ang balay.",
            "The house is not big.",
        ),
        (
            "hil",
            "The dog sees the house.",
            "Nakakita ang ido sang balay.",
            "The dog sees the house.",
        ),
        // Kapampangan (pam) — Philippine Austronesian VSO with `ing`/`king` & `ali`.
        (
            "pam",
            "The house is big.",
            "Maragul ing bale.",
            "The house is big.",
        ),
        (
            "pam",
            "The house is not big.",
            "Ali maragul ing bale.",
            "The house is not big.",
        ),
        (
            "pam",
            "The dog sees the house.",
            "Manakit ing asu king bale.",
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

    // Auto-detection for all 10 Wave-17 languages (including 22nd & 23rd world scripts:
    // Canadian Aboriginal Syllabics for Inuktitut and Syriac script for Syriac!).
    let store = PackStore::with_builtins();
    let detection_cases: &[(&str, &str)] = &[
        ("iu", "ᕿᒻᒥᖅ ᐃᒡᓗᒥᒃ ᑕᑯᔪᖅ."),
        ("syr", "ܟܠܒܐ ܚܙܐ ܒܝܬܐ."),
        ("nap", "O cane vede a casa."),
        ("srn", "A dagu si a oso."),
        ("kri", "Di dog si di os."),
        ("min", "Anjiang maliek rumah."),
        ("ace", "Asèë kalon rumoh."),
        ("ban", "Cicing ningalin umah."),
        ("hil", "Nakakita ang ido sang balay."),
        ("pam", "Manakit ing asu king bale."),
    ];
    for (expected_code, sample) in detection_cases {
        let detected = store
            .detect_language(sample)
            .unwrap_or_else(|| panic!("expected detection for {sample:?} ({expected_code})"));
        assert_eq!(
            detected.as_str(),
            *expected_code,
            "expected {sample:?} to auto-detect as {expected_code}, got {:?}",
            detected
        );
    }
}

#[test]
fn devin_review_regression_cases_for_indirect_wh_and_hiligaynon() {
    let en = tag("en");
    let fr = tag("fr");
    let de = tag("de");
    let ru = tag("ru");
    let eo = tag("eo");
    let hil = tag("hil");

    // 1. French bare `que` before an objectless verb (`lit`) stays declarative
    //    `Sconj` (`that`), never indirect `what`.
    let fr_que = SentenceAnalysis::read("L'enfant sait que le chien lit.", &fr)
        .expect("reads fr L'enfant sait que le chien lit.");
    assert_eq!(
        fr_que.realize(&fr, &en, &[]).unwrap(),
        "The child knows that the dog reads."
    );

    // 2. Direct quoted `what` questions still translate into French (only
    //    indirect non-quoted `Ccomp` `what` is refused until `ce que` exists).
    let quoted_what = SentenceAnalysis::read("The child asks, \"What does the dog see?\"", &en)
        .expect("reads en quoted what question");
    let fr_quoted = quoted_what
        .realize(&en, &fr, &[])
        .expect("French quoted direct `what` question must succeed");
    assert!(
        fr_quoted.to_lowercase().contains("que voit le chien?"),
        "expected French quoted `que voit le chien?`, got {fr_quoted:?}"
    );

    // 3 & 4. Control verb `want` + `Xcomp` (`wants to help`) attaches `wh` to
    //        `help` (governing Russian/German dative `кому`/`wem`) and extracts
    //        it to the clause opener across EN, RU, DE, EO (both indirect & matrix).
    let en_want_help = SentenceAnalysis::read("The child knows who the dog wants to help.", &en)
        .expect("reads en The child knows who the dog wants to help.");
    assert_eq!(
        en_want_help.realize(&en, &en, &[]).unwrap(),
        "The child knows who the dog wants to help."
    );
    assert_eq!(
        en_want_help.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, кому собака хочет помогать."
    );
    assert_eq!(
        en_want_help.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wem der Hund helfen will."
    );
    assert_eq!(
        en_want_help.realize(&en, &eo, &[]).unwrap(),
        "La infano scias kiun la hundo volas helpi."
    );

    let de_want_help = SentenceAnalysis::read("Das Kind weiß, wem der Hund helfen will.", &de)
        .expect("reads de Das Kind weiß, wem der Hund helfen will.");
    assert_eq!(
        de_want_help.realize(&de, &en, &[]).unwrap(),
        "The child knows who the dog wants to help."
    );
    assert_eq!(
        de_want_help.realize(&de, &ru, &[]).unwrap(),
        "Ребёнок знает, кому собака хочет помогать."
    );

    let en_matrix_want_help = SentenceAnalysis::read("Who does the dog want to help?", &en)
        .expect("reads en Who does the dog want to help?");
    assert_eq!(
        en_matrix_want_help.realize(&en, &de, &[]).unwrap(),
        "Wem will der Hund helfen?"
    );
    assert_eq!(
        en_matrix_want_help.realize(&en, &ru, &[]).unwrap(),
        "Кому собака хочет помогать?"
    );

    // 5. Nested German `dass` + indirect `wh` attaches the inner `wh`-clause to
    //    `der Mann weiß`, not the outer `Das Kind weiß`.
    let de_nested = SentenceAnalysis::read(
        "Das Kind weiß, dass der Mann weiß, wen der Hund sieht.",
        &de,
    )
    .expect("reads nested German dass + indirect wh");
    assert_eq!(
        de_nested.realize(&de, &en, &[]).unwrap(),
        "The child knows that the man knows who the dog sees."
    );
    assert_eq!(
        de_nested.realize(&de, &ru, &[]).unwrap(),
        "Ребёнок знает, что человек знает, кого собака видит."
    );

    // 6. Hiligaynon past `saw` must be honestly refused rather than emitting
    //    patient-focus `nakita` with actor-focus `ang`/`sang` markers.
    let en_saw = SentenceAnalysis::read("The dog saw the child.", &en).unwrap();
    assert!(
        en_saw.realize(&en, &hil, &[]).is_err(),
        "Hiligaynon past `saw` must be refused instead of reversing roles with patient-focus `nakita`"
    );

    // 7. French and Spanish direct object `wh`-questions with a control verb
    //    invert cleanly (`Que veut voir le chien?`, `Qué quiere ver el perro?`),
    //    while French indirect `qui` under a control verb keeps non-inverted order.
    let es = tag("es");
    let en_want_see_q = SentenceAnalysis::read("What does the dog want to see?", &en)
        .expect("reads en What does the dog want to see?");
    assert_eq!(
        en_want_see_q.realize(&en, &fr, &[]).unwrap(),
        "Que veut voir le chien?"
    );
    assert_eq!(
        en_want_see_q.realize(&en, &es, &[]).unwrap(),
        "Qué quiere ver el perro?"
    );
    let en_indirect_want_see =
        SentenceAnalysis::read("The child knows who the dog wants to see.", &en)
            .expect("reads en The child knows who the dog wants to see.");
    assert_eq!(
        en_indirect_want_see.realize(&en, &fr, &[]).unwrap(),
        "L'enfant sait qui le chien veut voir."
    );

    // 8. Nested German `fragen will, wen der Hund sieht.` attaches the inner
    //    `Ccomp` to `fragen` (not `will`) and still linearizes it after `will`.
    let de_fragen_will = SentenceAnalysis::read(
        "Das Kind weiß, dass der Mann fragen will, wen der Hund sieht.",
        &de,
    )
    .expect("reads de Das Kind weiß, dass der Mann fragen will, wen der Hund sieht.");
    let fragen_idx = de_fragen_will
        .analysis
        .words
        .iter()
        .position(|w| w.form == "fragen")
        .expect("fragen token");
    let sieht_idx = de_fragen_will
        .analysis
        .words
        .iter()
        .position(|w| w.form == "sieht")
        .expect("sieht token");
    assert_eq!(
        de_fragen_will.analysis.words[sieht_idx].head,
        Some(fragen_idx),
        "inner indirect question `sieht` must attach to `fragen`, not `will`"
    );
    assert_eq!(
        de_fragen_will.realize(&de, &de, &[]).unwrap(),
        "Das Kind weiß, dass der Mann fragen will, wen der Hund sieht."
    );
    assert_eq!(
        de_fragen_will.realize(&de, &en, &[]).unwrap(),
        "The child knows that the man wants to ask who the dog sees."
    );
}
