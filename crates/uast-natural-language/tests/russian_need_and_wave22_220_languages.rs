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
fn cross_lingual_need_and_russian_short_form_dative_experiencer() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. ONE English analysis lowers to Russian dative-experiencer short form
    //    (`нужна`), German (`brauchen`), Spanish (`necesitar`), and Esperanto (`bezoni`).
    let en_need = SentenceAnalysis::read("The child needs the book.", &en)
        .expect("reads en The child needs the book.");
    assert_eq!(
        en_need.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнку нужна книга."
    );
    assert_eq!(
        en_need.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind braucht das Buch."
    );
    assert_eq!(
        en_need.realize(&en, &es, &[]).expect("en->es"),
        "El niño necesita el libro."
    );
    assert_eq!(
        en_need.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano bezonas la libron."
    );
    // French uses multi-word `avoir besoin de`, so `en -> fr` honestly refuses.
    assert!(en_need.realize(&en, &fr, &[]).is_err());

    // 2. Russian short-form stimulus agreement across Masc/Fem/Neut/Plur,
    //    pronominal dative, negation, and `wh`-questions.
    assert_eq!(
        translate_one("en", "ru", "The child needs the house."),
        "Ребёнку нужен дом."
    );
    assert_eq!(
        translate_one("en", "ru", "The child needs the books."),
        "Ребёнку нужны книги."
    );
    assert_eq!(
        translate_one("en", "ru", "I need the book."),
        "Мне нужна книга."
    );
    assert_eq!(
        translate_one("en", "ru", "The child does not need the book."),
        "Ребёнку не нужна книга."
    );
    assert_eq!(
        translate_one("en", "ru", "Who needs the book?"),
        "Кому нужна книга?"
    );
    assert_eq!(
        translate_one("en", "ru", "What does the child need?"),
        "Что ребёнку нужно?"
    );
    assert_eq!(
        translate_one("en", "ru", "The child needs the house and the book."),
        "Ребёнку нужны дом и книга."
    );
    assert_eq!(
        translate_one("en", "ru", "The child knows who needs the book."),
        "Ребёнок знает, кому нужна книга."
    );
    assert_eq!(
        translate_one("en", "de", "Who needs the book?"),
        "Wer braucht das Buch?"
    );
    assert_eq!(
        translate_one("en", "es", "Who needs the book?"),
        "Quién necesita el libro?"
    );
    assert_eq!(
        translate_one("en", "eo", "What does the child need?"),
        "Kion la infano bezonas?"
    );

    // 3. Past tense across EN/DE/ES/EO (and honest refusal in RU without `была нужна`).
    let en_needed = SentenceAnalysis::read("The child needed the book.", &en)
        .expect("reads en The child needed the book.");
    assert_eq!(
        en_needed.realize(&en, &de, &[]).expect("en->de past"),
        "Das Kind brauchte das Buch."
    );
    assert_eq!(
        en_needed.realize(&en, &es, &[]).expect("en->es past"),
        "El niño necesitó el libro."
    );
    assert_eq!(
        en_needed.realize(&en, &eo, &[]).expect("en->eo past"),
        "La infano bezonis la libron."
    );
    assert!(en_needed.realize(&en, &ru, &[]).is_err());

    // 4. Reverse from BOTH Russian orders (`Ребёнку нужна книга.` and stimulus-first
    //    `Книга нужна ребёнку.`): ONE analysis lowers to EN, DE, ES, EO.
    for ru_src in ["Ребёнку нужна книга.", "Книга нужна ребёнку."]
    {
        let analyzed = SentenceAnalysis::read(ru_src, &ru)
            .unwrap_or_else(|e| panic!("reads ru {ru_src:?}: {e}"));
        assert_eq!(
            analyzed.realize(&ru, &en, &[]).expect("ru->en"),
            "Child needs book."
        );
        assert_eq!(
            analyzed.realize(&ru, &eo, &[]).expect("ru->eo"),
            "Infano bezonas libron."
        );
    }
    assert_eq!(
        translate_one("ru", "en", "Мне нужны книги."),
        "I need books."
    );
    assert_eq!(
        translate_one("ru", "en", "Кому нужна книга?"),
        "Who needs book?"
    );
    assert_eq!(
        translate_one("ru", "en", "Что нужно ребёнку?"),
        "What does child need?"
    );
    // Modal `нужно` (`UPos::Aux`) still works alongside nominal predicate `нужно` (`UPos::Verb`).
    assert_eq!(
        translate_one("ru", "en", "Ребёнку нужно видеть дом."),
        "Child must see house."
    );

    // 5. Honest rejections for Russian short-form agreement mismatches.
    assert!(SentenceAnalysis::read("Ребёнку нужен книга.", &ru).is_err());
    assert!(SentenceAnalysis::read("Ребёнку нужна дом.", &ru).is_err());
    assert!(SentenceAnalysis::read("Ребёнку нужна книги.", &ru).is_err());
}

#[test]
fn wave22_world_languages_bring_builtin_profiles_to_220() {
    let en = tag("en");
    let zh = tag("zh");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 220,
        "expected at least 220 built-in languages"
    );

    let catalog = Catalog::builtin();
    let store = PackStore::with_builtins();
    let cases: &[(&str, &str, &str, &str, &str, WritingSystem)] = &[
        (
            "lis",
            "ꓦꓲ ꓪꓴ.",
            "ꓦꓲ ꓟ ꓪꓴ.",
            "ꓮꓠꓪ ꓦꓲ ꓟꓳ.",
            "ꓜꓳ ꓔꓳꓶ ꓘꓳ.",
            WritingSystem::Lisu,
        ),
        (
            "bax",
            "ꛕꚧ ꛛꚬ.",
            "ꛕꚧ ꛛꚬ ꛥ.",
            "ꛌꛄ ꛆꛇ ꛕꚧ.",
            "ꛉꚳ ꛘꚶ ꛙꛃ.",
            WritingSystem::Bamum,
        ),
        (
            "dyu",
            "Lu ka belebele.",
            "Lu man belebele.",
            "Wuluni lu yé.",
            "Denmisɛn kitabu kalan.",
            WritingSystem::Latin,
        ),
        (
            "sus",
            "Banxi na xunbe.",
            "Banxi muna xunbe.",
            "Bare banxi to.",
            "Di kitabui xaran.",
            WritingSystem::Latin,
        ),
        (
            "snk",
            "Konpe ni xoore.",
            "Konpe ntaa xoore.",
            "Wulle konpe wari.",
            "Lenme kitaabe xara.",
            WritingSystem::Latin,
        ),
        (
            "vls",
            "Et uus is grôot.",
            "Et uus is nie grôot.",
            "Den ound ziet et uus.",
            "Et kiend leest et boek.",
            WritingSystem::Latin,
        ),
        (
            "li",
            "Et hoes is groet.",
            "Et hoes is neet groet.",
            "De hóndj zuut et hoes.",
            "Et kindj laes et book.",
            WritingSystem::Latin,
        ),
        (
            "ch",
            "Dangkulo i guma.",
            "Ti dangkulo i guma.",
            "Liʼeʼ i galagu i guma.",
            "Taitai i patgon i lepblo.",
            WritingSystem::Latin,
        ),
        (
            "bbc",
            "Balga jabu.",
            "Ndang balga jabu.",
            "Marnida biang jabu.",
            "Manjaha dakdanak buku.",
            WritingSystem::Latin,
        ),
        (
            "bi",
            "Haos i bigfala.",
            "Haos i no bigfala.",
            "Dog i luk haos.",
            "Pikinini i ridim buk.",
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
}
