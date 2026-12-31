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
fn core_verbs_write_build_find_and_russian_short_passives_transfer_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Active `write`, `build`, `find`: one English analysis lowers cleanly
    //    into all 6 core languages without reparsing.
    for (en_sent, ru_exp, de_exp, fr_exp, es_exp, eo_exp) in [
        (
            "The man writes the book.",
            "Человек пишет книгу.",
            "Der Mann schreibt das Buch.",
            "L'homme écrit le livre.",
            "El hombre escribe el libro.",
            "La viro skribas la libron.",
        ),
        (
            "The man built the house.",
            "Человек строил дом.",
            "Der Mann baute das Haus.",
            "L'homme construisait la maison.",
            "El hombre construyó la casa.",
            "La viro konstruis la domon.",
        ),
        (
            "The child finds the book.",
            "Ребёнок находит книгу.",
            "Das Kind findet das Buch.",
            "L'enfant trouve le livre.",
            "El niño encuentra el libro.",
            "La infano trovas la libron.",
        ),
    ] {
        let parsed = SentenceAnalysis::read(en_sent, &en)
            .unwrap_or_else(|e| panic!("failed to read {en_sent:?}: {e}"));
        assert_eq!(parsed.realize(&en, &ru, &[]).expect("->ru"), ru_exp);
        assert_eq!(parsed.realize(&en, &de, &[]).expect("->de"), de_exp);
        assert_eq!(parsed.realize(&en, &fr, &[]).expect("->fr"), fr_exp);
        assert_eq!(parsed.realize(&en, &es, &[]).expect("->es"), es_exp);
        assert_eq!(parsed.realize(&en, &eo, &[]).expect("->eo"), eo_exp);
    }

    // 2. Russian short-form past passive participles (`написан/а/о/ы`,
    //    `построен/а/о/ы`, `найден/а/о/ы`) with gender/number agreement,
    //    zero present copula, overt past/future `быть`, and bare instrumental agents.
    for (en_sent, ru_exp) in [
        (
            "The book is written by the man.",
            "Книга написана человеком.",
        ),
        (
            "The book was written by the man.",
            "Книга была написана человеком.",
        ),
        (
            "The book will be written by the man.",
            "Книга будет написана человеком.",
        ),
        (
            "The book is not written by the man.",
            "Книга не написана человеком.",
        ),
        (
            "The book was not written by the man.",
            "Книга не была написана человеком.",
        ),
        ("The house is built by the man.", "Дом построен человеком."),
        (
            "The house was built by the man.",
            "Дом был построен человеком.",
        ),
        (
            "The books are found by the child.",
            "Книги найдены ребёнком.",
        ),
        (
            "The books were found by the child.",
            "Книги были найдены ребёнком.",
        ),
    ] {
        assert_eq!(
            translate_one("en", "ru", en_sent),
            ru_exp,
            "en -> ru passive for {en_sent:?}"
        );
    }

    // German eventive (`werden`) vs state/resultative (`sein`) passive into Russian:
    // ongoing `wird gebaut` -> imperfective synthetic `строится`, while completed
    // state `ist gebaut` -> perfective short participle `построен`.
    assert_eq!(
        translate_one("de", "ru", "Das Haus wird jetzt gebaut."),
        "Дом сейчас строится."
    );
    assert_eq!(
        translate_one("de", "ru", "Das Buch wird von dem Mann geschrieben."),
        "Книга пишется человеком."
    );
    assert_eq!(
        translate_one("de", "ru", "Das Buch wurde von dem Mann geschrieben."),
        "Книга писалась человеком."
    );
    assert_eq!(
        translate_one("de", "ru", "Das Haus ist gebaut."),
        "Дом построен."
    );
    // Modal passive into Russian preserves infinitive `быть` (`Книга может быть написана.`).
    assert_eq!(
        translate_one("en", "ru", "The book can be written."),
        "Книга может быть написана."
    );
    // Russian finite perfective active forms (`написал`, `построил`, `нашёл`, `напишет`).
    assert_eq!(
        translate_one("ru", "en", "Человек написал книгу."),
        "Man has written book."
    );
    assert_eq!(
        translate_one("ru", "en", "Человек построил дом."),
        "Man has built house."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок нашёл книгу."),
        "Child has found book."
    );
    assert_eq!(
        translate_one("ru", "en", "Человек напишет книгу."),
        "Man will write book."
    );

    // 3. Reverse direction: one Russian bare present short passive analysis
    //    (`Книга написана человеком.`) lowers into EN, DE, FR, ES, EO with
    //    present passive auxiliary + agent preposition (not past tense!).
    let ru_pres_pass = SentenceAnalysis::read("Книга написана человеком.", &ru)
        .expect("reads Russian bare short passive");
    assert_eq!(
        ru_pres_pass
            .realize(&ru, &en, &[])
            .expect("ru->en pres pass"),
        "Book is written by man."
    );
    assert_eq!(
        ru_pres_pass
            .realize(&ru, &de, &[])
            .expect("ru->de pres pass"),
        "Buch wird von Mann geschrieben."
    );
    assert_eq!(
        ru_pres_pass
            .realize(&ru, &fr, &[])
            .expect("ru->fr pres pass"),
        "Livre est écrit par homme."
    );
    assert_eq!(
        ru_pres_pass
            .realize(&ru, &es, &[])
            .expect("ru->es pres pass"),
        "Libro es escrito por hombre."
    );
    assert_eq!(
        ru_pres_pass
            .realize(&ru, &eo, &[])
            .expect("ru->eo pres pass"),
        "Libro estas skribita de viro."
    );
    // Ongoing Russian `-ся` passive lowers to Esperanto `-at-` (`skribata`),
    // while completed Esperanto `-it-` (`skribita`) lowers back to Russian `написана`.
    assert_eq!(
        translate_one("ru", "eo", "Книга пишется человеком."),
        "Libro estas skribata de viro."
    );
    assert_eq!(
        translate_one("eo", "ru", "La libro estas skribita de la viro."),
        "Книга написана человеком."
    );
    assert_eq!(
        translate_one("eo", "ru", "La libro estis skribita de la viro."),
        "Книга была написана человеком."
    );
    assert_eq!(
        translate_one("eo", "ru", "La libro estas skribata de la viro."),
        "Книга пишется человеком."
    );

    // 4. Reverse direction: Russian past short passive WITH `была`
    //    (`Книга была написана человеком.`) lowers into EN, DE, FR, ES, EO
    //    with past passive auxiliary + agent preposition (`by`/`von`/`par`/`por`/`de`).
    let ru_past_pass = SentenceAnalysis::read("Книга была написана человеком.", &ru)
        .expect("reads Russian past short passive");
    assert_eq!(
        ru_past_pass
            .realize(&ru, &en, &[])
            .expect("ru->en past pass"),
        "Book was written by man."
    );
    assert_eq!(
        ru_past_pass
            .realize(&ru, &de, &[])
            .expect("ru->de past pass"),
        "Buch wurde von Mann geschrieben."
    );
    assert_eq!(
        ru_past_pass
            .realize(&ru, &fr, &[])
            .expect("ru->fr past pass"),
        "Livre était écrit par homme."
    );
    assert_eq!(
        ru_past_pass
            .realize(&ru, &es, &[])
            .expect("ru->es past pass"),
        "Libro era escrito por hombre."
    );
    assert_eq!(
        ru_past_pass
            .realize(&ru, &eo, &[])
            .expect("ru->eo past pass"),
        "Libro estis skribita de viro."
    );

    // Negative, agentless, locative-PP, self-hop, and future Russian short passives.
    assert_eq!(
        translate_one("ru", "en", "Книга не написана человеком."),
        "Book is not written by man."
    );
    assert_eq!(
        translate_one("ru", "en", "Книга не была написана человеком."),
        "Book was not written by man."
    );
    assert_eq!(
        translate_one("ru", "en", "Дом построен человеком."),
        "House is built by man."
    );
    assert_eq!(
        translate_one("ru", "en", "Книги найдены ребёнком."),
        "Books are found by child."
    );
    assert_eq!(
        translate_one("ru", "en", "Книга написана."),
        "Book is written."
    );
    assert_eq!(
        translate_one("ru", "en", "Книга написана в доме."),
        "Book is written in house."
    );
    assert_eq!(
        translate_one("ru", "ru", "Книга написана человеком."),
        "Книга написана человеком."
    );
    assert_eq!(
        translate_one("ru", "eo", "Книга будет написана человеком."),
        "Libro estos skribita de viro."
    );
    assert_eq!(
        translate_one("ru", "en", "Книга будет написана человеком."),
        "Book will be written by man."
    );
    // Postposed subjects (`Найдена книга.`), disjunctive singular subjects
    // (`Дом или человек найден.`), and quantified neuter singular agreement
    // (`Пять книг найдено.`) are all valid Russian short passives.
    assert_eq!(
        translate_one("ru", "en", "Найдена книга."),
        "Book is found."
    );
    assert_eq!(
        translate_one("ru", "en", "Дом или человек найден."),
        "House or man is found."
    );
    assert_eq!(
        translate_one("ru", "en", "Пять книг найдено."),
        "Five books are found."
    );
    assert!(
        SentenceAnalysis::read("Найдена человеком.", &ru).is_err(),
        "subjectless Russian short passive participle with only an instrumental oblique must be refused"
    );

    // A Russian short-form passive participle must reject a direct object and
    // reject gender/number agreement mismatches with its subject.
    assert!(
        SentenceAnalysis::read("Книга написана дом.", &ru).is_err(),
        "Russian short passive participle must not govern an accusative direct object"
    );
    assert!(
        SentenceAnalysis::read("Книга написан человеком.", &ru).is_err(),
        "Russian short passive participle must reject feminine subject + masculine participle"
    );
    assert!(
        SentenceAnalysis::read("Книга была написан человеком.", &ru).is_err(),
        "Russian auxiliary short passive must reject participle gender mismatch"
    );
    assert!(
        SentenceAnalysis::read("Книга написана человек.", &ru).is_err(),
        "Russian short passive must reject nominative non-instrumental agent"
    );
}

#[test]
fn wave32_ten_languages_reach_320_builtins_and_52_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 320,
        "expected at least 320 built-in languages after Wave 32, got {}",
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
        scripts.len() >= 52,
        "expected at least 52 distinct world scripts across 320 built-ins, got {}",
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
            code: "xpr",
            cop_aff: "𐭁𐭉𐭕 𐭓𐭁 𐭀𐭎𐭕.",
            cop_neg: "𐭁𐭉𐭕 𐭍𐭉 𐭓𐭁 𐭀𐭎𐭕.",
            verb_see: "𐭊𐭋𐭁 𐭁𐭉𐭕 𐭅𐭉𐭍𐭉𐭕.",
            verb_read: "𐭐𐭅𐭇𐭓 𐭍𐭐𐭔𐭕 𐭐𐭕𐭅𐭀𐭍𐭕.",
            verb_neg_see: "𐭊𐭋𐭁 𐭁𐭉𐭕 𐭍𐭉 𐭅𐭉𐭍𐭉𐭕.",
            expected_script: WritingSystem::InscriptionalParthian,
        },
        WaveCase {
            code: "xng",
            cop_aff: "ꡂꡦꡘ ꡗꡦꡁꡦ ꡎꡟꡗꡟ.",
            cop_neg: "ꡂꡦꡘ ꡟꡙꡟ ꡗꡦꡁꡦ ꡎꡟꡗꡟ.",
            verb_see: "ꡋꡡꡢꡡꡗ ꡂꡦꡘ ꡟꡛꡦꡗꡟ.",
            verb_read: "ꡁꡦꡟꡁꡦꡊ ꡎꡞꡆꡞꡂ ꡟꡢꡛꡞꡗꡟ.",
            verb_neg_see: "ꡋꡡꡢꡡꡗ ꡂꡦꡘ ꡟꡙꡟ ꡟꡛꡦꡗꡟ.",
            expected_script: WritingSystem::PhagsPa,
        },
        WaveCase {
            code: "sux",
            cop_aff: "𒂍 𒃲𒆷 𒀀𒄠.",
            cop_neg: "𒂍 𒉡 𒃲𒆷 𒀀𒄠.",
            verb_see: "𒌨𒂠 𒂍 𒈬𒌦𒁀𒅈.",
            verb_read: "𒌉𒈬 𒁾𒁀 𒈬𒌦𒅆𒋾.",
            verb_neg_see: "𒌨𒂠 𒂍 𒉡 𒈬𒌦𒁀𒅈.",
            expected_script: WritingSystem::Cuneiform,
        },
        WaveCase {
            code: "fro",
            cop_aff: "Maisun est grant.",
            cop_neg: "Maisun nen est grant.",
            verb_see: "Chen veit maisun.",
            verb_read: "Enfes list escript.",
            verb_neg_see: "Chen nen veit maisun.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "goh",
            cop_aff: "Hûs ist mihhil.",
            cop_neg: "Hûs ni ist mihhil.",
            verb_see: "Hunt gisihit hûs.",
            verb_read: "Chind lisit buoh.",
            verb_neg_see: "Hunt ni gisihit hûs.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "quc",
            cop_aff: "Ja nim.",
            cop_neg: "Ja man nim.",
            verb_see: "Tzʼiʼ krilo ja.",
            verb_read: "Akʼal kusikʼij wuj.",
            verb_neg_see: "Tzʼiʼ man krilo ja.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "cho",
            cop_aff: "Chokka chito.",
            cop_neg: "Chokka chito kiyo.",
            verb_see: "Ofi chokka pisa.",
            verb_read: "Alla holisso holissopisa.",
            verb_neg_see: "Ofi chokka pisa kiyo.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "mic",
            cop_aff: "Wenji'kuom meskilk.",
            cop_neg: "Wenji'kuom mu meskilk.",
            verb_see: "Lmu'j nemi'k wenji'kuom.",
            verb_read: "Mijua'ji'j ekitm wi'katikn.",
            verb_neg_see: "Lmu'j mu nemi'k wenji'kuom.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "lbe",
            cop_aff: "Къатта хъунмасса бур.",
            cop_neg: "Къатта хъунмасса бакъар.",
            verb_see: "Ккаччи къатта ххалбай.",
            verb_read: "Оьрчӏ лу ккалай.",
            verb_neg_see: "Ккаччи къатта къаххалбай.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "rup",
            cop_aff: "Casã easti mari.",
            cop_neg: "Casã nu easti mari.",
            verb_see: "Cãni veadi casã.",
            verb_read: "Ficior ghivãseashti carti.",
            verb_neg_see: "Cãni nu veadi casã.",
            expected_script: WritingSystem::Latin,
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

    // Shared-script uncertainty through the graded fit (FF-2, FF-6) and Cuneiform
    // Akkadian/Sumerian disambiguation:
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "𐭀𐭁𐭂 𐭃𐭄.";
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
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "ꡀꡁꡂ ꡃꡄ.";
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
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "𒂍.";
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
    assert_eq!(
        store.detect_language("𒌨 𒂍 𒄿𒈥."),
        Some(tag("akk")),
        "Akkadian Cuneiform sentence must disambiguate to akk"
    );
    assert_eq!(
        store.detect_language("𒌨𒂠 𒂍 𒈬𒌦𒁀𒅈."),
        Some(tag("sux")),
        "Sumerian Cuneiform sentence must disambiguate to sux"
    );
}
