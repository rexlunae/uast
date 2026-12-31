use std::collections::HashSet;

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
fn open_close_buy_door_window_transfer_across_seven_languages_including_neuter_russian_passives() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. Active `open`, `close`, `buy` with `door` & `window`: one English
    //    analysis lowers cleanly across all 7 core languages (including
    //    Japanese ichidan `開ける`/`閉める` and godan-u `買う` -> `買った`!).
    for (en_sent, ru_exp, de_exp, fr_exp, es_exp, eo_exp, ja_exp) in [
        (
            "The man opens the door.",
            "Человек открывает дверь.",
            "Der Mann öffnet die Tür.",
            "L'homme ouvre la porte.",
            "El hombre abre la puerta.",
            "La viro malfermas la pordon.",
            "男が戸を開ける。",
        ),
        (
            "The child closed the window.",
            "Ребёнок закрывал окно.",
            "Das Kind schloss das Fenster.",
            "L'enfant fermait la fenêtre.",
            "El niño cerró la ventana.",
            "La infano fermis la fenestron.",
            "子供が窓を閉めた。",
        ),
        (
            "The child bought the book.",
            "Ребёнок покупал книгу.",
            "Das Kind kaufte das Buch.",
            "L'enfant achetait le livre.",
            "El niño compró el libro.",
            "La infano aĉetis la libron.",
            "子供が本を買った。",
        ),
    ] {
        let parsed = SentenceAnalysis::read(en_sent, &en)
            .unwrap_or_else(|e| panic!("failed to read {en_sent:?}: {e}"));
        assert_eq!(parsed.realize(&en, &ru, &[]).expect("->ru"), ru_exp);
        assert_eq!(parsed.realize(&en, &de, &[]).expect("->de"), de_exp);
        assert_eq!(parsed.realize(&en, &fr, &[]).expect("->fr"), fr_exp);
        assert_eq!(parsed.realize(&en, &es, &[]).expect("->es"), es_exp);
        assert_eq!(parsed.realize(&en, &eo, &[]).expect("->eo"), eo_exp);
        assert_eq!(parsed.realize(&en, &ja, &[]).expect("->ja"), ja_exp);
    }

    // 2. Japanese ichidan (`開けた`/`閉めない`) and godan-u (`買った`/`買わない`)
    //    reverse morphology lowers cleanly through the shared semantic layer.
    assert_eq!(
        translate_one("ja", "en", "男は戸を開けた。"),
        "Man opened door."
    );
    assert_eq!(
        translate_one("ja", "en", "子供は窓を閉めない。"),
        "Child does not close window."
    );
    assert_eq!(
        translate_one("ja", "en", "子供は本を買わなかった。"),
        "Child did not buy book."
    );

    // 3. Russian NEUTER (`окно -> открыто / было открыто`), FEMININE (`дверь ->
    //    закрыта`), and PLURAL (`окна -> открыты`, `книги -> куплены`) short-form
    //    passive participles + Russian perfective finite active forms (`открыл`,
    //    `закрыл`, `купил`).
    assert_eq!(
        translate_one("en", "ru", "The window is opened by the man."),
        "Окно открыто человеком."
    );
    assert_eq!(
        translate_one("en", "ru", "The window was opened by the man."),
        "Окно было открыто человеком."
    );
    assert_eq!(
        translate_one("en", "ru", "The door is closed by the child."),
        "Дверь закрыта ребёнком."
    );
    assert_eq!(
        translate_one("en", "ru", "The books were bought by the child."),
        "Книги были куплены ребёнком."
    );
    assert_eq!(
        translate_one("ru", "en", "Окно было открыто человеком."),
        "Window was opened by man."
    );
    assert_eq!(
        translate_one("ru", "eo", "Окно открыто человеком."),
        "Fenestro estas malfermita de viro."
    );
    assert_eq!(
        translate_one("de", "ru", "Das Fenster wird jetzt geöffnet."),
        "Окно сейчас открывается."
    );
    assert_eq!(
        translate_one("ru", "en", "Человек открыл окно."),
        "Man has opened window."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок купил книгу."),
        "Child has bought book."
    );
    // Russian perfective imperatives (`Напиши книгу!`, `Открой дверь!`),
    // perfective infinitives (`Человек хочет написать книгу.`), definite-past
    // `вчера` simple past (`Человек написал книгу вчера.` -> `wrote`), and
    // `е`/`ё` orthographic variants (`нашел`/`найдет`) all transfer cleanly;
    // coordinated quantifier subjects (`Пять книг и собака найдено.`) and
    // locative `находится` (`Книга находится в доме.`) are not misread.
    assert_eq!(translate_one("ru", "en", "Напиши книгу!"), "Write book!");
    assert_eq!(translate_one("ru", "en", "Открой дверь!"), "Open door!");
    assert_eq!(
        translate_one("ru", "en", "Человек хочет написать книгу."),
        "Man wants to write book."
    );
    assert_eq!(
        translate_one("ru", "en", "Человек написал книгу вчера."),
        "Man wrote book yesterday."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребенок нашел книгу."),
        "Child has found book."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребенок найдет книгу."),
        "Child will find book."
    );
    assert!(
        SentenceAnalysis::read("Пять книг и собака найдено.", &ru).is_err(),
        "coordinated subject with leading quantifier must require plural passive participle"
    );
    assert!(
        SentenceAnalysis::read("Книга находится в доме.", &ru).is_err(),
        "Russian locative `находится` must not be misread as passive `uast:find`"
    );
}

#[test]
fn wave33_ten_languages_reach_330_builtins_and_59_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 330,
        "expected at least 330 built-in languages after Wave 33, got {}",
        languages.len()
    );

    let catalog = Catalog::builtin();
    let scripts: HashSet<String> = languages
        .iter()
        .filter_map(|lang| {
            catalog.language(lang).and_then(|rec| {
                rec.scripts
                    .first()
                    .map(|s| s.system.code().as_str().to_string())
            })
        })
        .collect();
    assert!(
        scripts.len() >= 59,
        "expected at least 59 distinct world scripts across 330 built-ins, got {}",
        scripts.len()
    );

    let en = tag("en");
    let zh = tag("zh");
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
            code: "kaw",
            cop_aff: "ꦈꦩꦃ ꦄꦒꦼꦁ.",
            cop_neg: "ꦈꦩꦃ ꦠꦤ꧀ ꦄꦒꦼꦁ.",
            verb_see: "ꦄꦱꦸ ꦠꦸꦩꦶꦔꦭ꧀ ꦈꦩꦃ.",
            verb_read: "ꦄꦤꦏ꧀ ꦄꦩꦕ ꦥꦸꦱ꧀ꦠꦏ.",
            verb_neg_see: "ꦄꦱꦸ ꦠꦤ꧀ ꦠꦸꦩꦶꦔꦭ꧀ ꦈꦩꦃ.",
            expected_script: WritingSystem::Javanese,
        },
        WaveCase {
            code: "sas",
            cop_aff: "ᬩᬮᬾ ᬩᬾᬮᬾᬓ᭄.",
            cop_neg: "ᬩᬮᬾ ᬦ᭄ᬤᬾᬓ᭄ ᬩᬾᬮᬾᬓ᭄.",
            verb_see: "ᬳᬘᭀᬂ ᬕᬶᬢᬓ᭄ ᬩᬮᬾ.",
            verb_read: "ᬓᬦᬓ᭄ ᬩᬘ ᬩᬸᬓᬸ.",
            verb_neg_see: "ᬳᬘᭀᬂ ᬦ᭄ᬤᬾᬓ᭄ ᬕᬶᬢᬓ᭄ ᬩᬮᬾ.",
            expected_script: WritingSystem::Balinese,
        },
        WaveCase {
            code: "mak",
            cop_aff: "ᨅᨒ ᨒᨚᨄᨚ.",
            cop_neg: "ᨅᨒ ᨈᨙᨊ ᨒᨚᨄᨚ.",
            verb_see: "ᨀᨚᨀᨚ ᨌᨗᨊᨗ ᨅᨒ.",
            verb_read: "ᨕᨊ ᨅᨌ ᨅᨚᨀᨚ.",
            verb_neg_see: "ᨀᨚᨀᨚ ᨈᨙᨊ ᨌᨗᨊᨗ ᨅᨒ.",
            expected_script: WritingSystem::Buginese,
        },
        WaveCase {
            code: "btx",
            cop_aff: "ᯒᯮᯔᯂ᯳ ᯅᯞᯪᯊ᯳.",
            cop_neg: "ᯒᯮᯔᯂ᯳ ᯞ ᯅᯞᯪᯊ᯳.",
            verb_see: "ᯅᯪᯀᯂ᯳ ᯀᯪᯑᯂ᯳ ᯒᯮᯔᯂ᯳.",
            verb_read: "ᯀᯊᯂ᯳ ᯀᯬᯎᯩ ᯇᯮᯘ᯳ᯗᯂ.",
            verb_neg_see: "ᯅᯪᯀᯂ᯳ ᯞ ᯀᯪᯑᯂ᯳ ᯒᯮᯔᯂ᯳.",
            expected_script: WritingSystem::Batak,
        },
        WaveCase {
            code: "osn",
            cop_aff: "ᮄᮙᮂ ᮌᮨᮓᮦ.",
            cop_neg: "ᮄᮙᮂ ᮠᮔ᮪ᮒᮩ ᮌᮨᮓᮦ.",
            verb_see: "ᮃᮔ᮪ᮏᮤᮀ ᮔᮨᮔ᮪ᮏᮧ ᮄᮙᮂ.",
            verb_read: "ᮘᮥᮓᮊ᮪ ᮙᮎ ᮊᮤᮒᮘ᮪.",
            verb_neg_see: "ᮃᮔ᮪ᮏᮤᮀ ᮠᮔ᮪ᮒᮩ ᮔᮨᮔ᮪ᮏᮧ ᮄᮙᮂ.",
            expected_script: WritingSystem::Sundanese,
        },
        WaveCase {
            code: "mag",
            cop_aff: "𑂐𑂩 𑂥𑂚 𑂯𑂉.",
            cop_neg: "𑂐𑂩 𑂢 𑂥𑂚 𑂯𑂉.",
            verb_see: "𑂍𑂳𑂍𑂳𑂩 𑂐𑂩 𑂠𑂵𑂎𑂯𑂱.",
            verb_read: "𑂥𑂳𑂞𑂩𑂳 𑂍𑂱𑂞𑂰𑂥 𑂣𑂛𑂯𑂱.",
            verb_neg_see: "𑂍𑂳𑂍𑂳𑂩 𑂐𑂩 𑂢 𑂠𑂵𑂎𑂯𑂱.",
            expected_script: WritingSystem::Kaithi,
        },
        WaveCase {
            code: "omr",
            cop_aff: "𑘑𑘨 𑘦𑘻𑘙 𑘁𑘮𑘹.",
            cop_neg: "𑘑𑘨 𑘡 𑘦𑘻𑘙 𑘁𑘮𑘹.",
            verb_see: "𑘎𑘳𑘝𑘿𑘨𑘰 𑘑𑘨 𑘢𑘰𑘮𑘝𑘻.",
            verb_read: "𑘩𑘹𑘎𑘨𑘳 𑘢𑘻𑘞𑘲 𑘪𑘰𑘓𑘝𑘻.",
            verb_neg_see: "𑘎𑘳𑘝𑘿𑘨𑘰 𑘑𑘨 𑘡 𑘢𑘰𑘮𑘝𑘻.",
            expected_script: WritingSystem::Modi,
        },
        WaveCase {
            code: "chk",
            cop_aff: "Imw watten.",
            cop_neg: "Imw ese watten.",
            verb_see: "Konak kúna imw.",
            verb_read: "Semirit állea puk.",
            verb_neg_see: "Konak ese kúna imw.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "lld",
            cop_aff: "Ćiasa é gran.",
            cop_neg: "Ćiasa ne é gran.",
            verb_see: "Ćian vëiga ćiasa.",
            verb_read: "Mut liej liber.",
            verb_neg_see: "Ćian ne vëiga ćiasa.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "tab",
            cop_aff: "Хул аьхю ву.",
            cop_neg: "Хул аьхю дар.",
            verb_see: "Ху хул рябкъюра.",
            verb_read: "Бицӏир китаб урхура.",
            verb_neg_see: "Ху хул рябкъюрадар.",
            expected_script: WritingSystem::Cyrillic,
        },
    ];

    let en_cop_aff = SentenceAnalysis::read("The house is big.", &en).expect("en cop aff");
    let en_cop_neg = SentenceAnalysis::read("The house is not big.", &en).expect("en cop neg");
    let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
    let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
    let en_neg_see =
        SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");

    for case in cases {
        let lang = tag(case.code);
        assert!(
            LanguageProfile::for_language(&lang).is_some(),
            "missing profile for {}",
            case.code
        );
        let seed = Catalog::seed_for(&lang)
            .unwrap_or_else(|| panic!("missing seed catalog for {}", case.code));
        assert!(
            seed.language(&lang).is_some(),
            "seed for {} missing language record",
            case.code
        );
        let record = catalog
            .language(&lang)
            .unwrap_or_else(|| panic!("builtin catalog missing record for {}", case.code));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(&case.expected_script),
            "unexpected primary script for {}",
            case.code
        );

        assert_eq!(
            en_cop_aff.realize(&en, &lang, &[]).expect("en->cop aff"),
            case.cop_aff,
            "en -> {} cop_aff",
            case.code
        );
        assert_eq!(
            en_cop_neg.realize(&en, &lang, &[]).expect("en->cop neg"),
            case.cop_neg,
            "en -> {} cop_neg",
            case.code
        );
        assert_eq!(
            en_see.realize(&en, &lang, &[]).expect("en->see"),
            case.verb_see,
            "en -> {} verb_see",
            case.code
        );
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->read"),
            case.verb_read,
            "en -> {} verb_read",
            case.code
        );
        assert_eq!(
            en_neg_see.realize(&en, &lang, &[]).expect("en->neg see"),
            case.verb_neg_see,
            "en -> {} verb_neg_see",
            case.code
        );

        assert_eq!(
            translate_one(case.code, "en", case.cop_aff),
            "House is big.",
            "{} -> en cop_aff",
            case.code
        );
        assert_eq!(
            translate_one(case.code, "en", case.cop_neg),
            "House is not big.",
            "{} -> en cop_neg",
            case.code
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_see),
            "Dog sees house.",
            "{} -> en verb_see",
            case.code
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_read),
            "Child reads book.",
            "{} -> en verb_read",
            case.code
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_neg_see),
            "Dog does not see house.",
            "{} -> en verb_neg_see",
            case.code
        );

        let src_see = SentenceAnalysis::read(case.verb_see, &lang)
            .unwrap_or_else(|e| panic!("read({}, {:?}) failed: {e}", case.code, case.verb_see));
        assert_eq!(
            src_see.realize(&lang, &zh, &[]).expect("->zh"),
            "狗看房子。",
            "{} -> zh",
            case.code
        );

        assert_eq!(
            store.detect_language(case.verb_see),
            Some(lang.clone()),
            "auto-detection failed for {} ({:?})",
            case.code,
            case.verb_see
        );
    }

    // Shared-script uncertainty through the graded fit (FF-2, FF-6): a script one
    // catalogue language claims decides that language; a shared one decides nothing.
    for (_script_name, sample) in [
        ("Javanese", "ꦏꦐꦑ ꦒꦓ."),
        ("Balinese", "ᬓᬔᬕ ᬖᬗ."),
        ("Buginese", "ᨀᨁᨂ ᨃᨄ."),
        ("Batak", "ᯀᯁᯂ ᯃᯄ."),
        ("Sundanese", "ᮊᮌᮍ ᮎᮏ."),
        ("Kaithi", "𑂍𑂎𑂏 𑂐𑂑."),
        ("Modi", "𑘎𑘏𑘐 𑘑𑘒."),
    ] {
        // FF-2/FF-6: the graded fit discounts a script by how many catalogue
        // languages claim it and holds no hard-coded shared-script list, so
        // unmatched text in a script with one claimant decides that language on
        // script and orthography (555_556) and with several decides nothing.
        let script = WritingSystem::of(sample.chars().next().expect("non-empty sample"))
            .expect("the sample's script");
        let claimants: Vec<_> = catalog
            .languages
            .iter()
            .filter(|language| language.scripts.iter().any(|s| s.system == script))
            .map(|language| language.code.clone())
            .collect();
        let expected = if claimants.len() == 1 {
            Some(claimants[0].clone())
        } else {
            None
        };
        assert_eq!(
            store.detect_language(sample),
            expected,
            "graded detection of {script:?} text {sample:?}, claimants {claimants:?}"
        );
    }
}
