//! Integration tests for Milestone 58:
//! 1. Full seven-language locative existence unifying Japanese animate `いる`
//!    and inanimate `ある` (+ `に`) with English `be in`, Russian zero-copula
//!    / `быть в`, German `sein im/in`, French `être dans`, Spanish `estar en`,
//!    and Esperanto `esti en` across present, past, and negative clauses, with
//!    honest refusal when subject animacy cannot be established.
//! 2. Seven-language society & geography core (`uast:mother`, `uast:father`,
//!    `uast:teacher`, `uast:school`, `uast:village`, `uast:country`, `uast:ship`,
//!    `uast:island`), including Russian irregular `мать`/`матери`, fleeting-vowel
//!    `отец`/`отца`, German `Mütter`/`Väter`/`Dörfer`/`Länder`, French
//!    `l'école`/`l'île`.
//! 3. Wave 48 (+10 major living world languages -> **480 built-in languages**
//!    representing 130M+ speakers):
//!    `shi` (Tachelhit), `rif` (Tarifit), `gan` (Gan Chinese), `cdo` (Min Dong),
//!    `cjy` (Jinyu Chinese), `mnp` (Min Bei), `dhd` (Dhundari), `mtr` (Mewari),
//!    `bfy` (Bagheli), `bns` (Bundeli).

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let from_tag = tag(from);
    let to_tag = tag(to);
    let analyzed = SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|e| panic!("failed to analyse {from} {text:?}: {e}"));
    analyzed
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|e| panic!("failed to realize {from}->{to} {text:?}: {e}"))
}

#[test]
fn japanese_locative_existence_iru_and_aru_unify_all_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. Animate locative (`いる`): one English analysis lowers across ALL 6 targets!
    let dog_in = SentenceAnalysis::read("The dog is in the house.", &en).expect("reads en loc");
    assert_eq!(
        dog_in.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака в доме."
    );
    assert_eq!(
        dog_in.realize(&en, &de, &[]).expect("en->de"),
        "Der Hund ist im Haus."
    );
    assert_eq!(
        dog_in.realize(&en, &fr, &[]).expect("en->fr"),
        "Le chien est dans la maison."
    );
    assert_eq!(
        dog_in.realize(&en, &es, &[]).expect("en->es"),
        "El perro está en la casa."
    );
    assert_eq!(
        dog_in.realize(&en, &eo, &[]).expect("en->eo"),
        "La hundo estas en la domo."
    );
    assert_eq!(
        dog_in.realize(&en, &ja, &[]).expect("en->ja"),
        "犬が家にいる。"
    );

    // 2. Inanimate locative (`ある`) + past + negative + Russian zero-copula -> JA!
    assert_eq!(
        translate_one("en", "ja", "The book is in the room."),
        "本が部屋にある。"
    );
    assert_eq!(
        translate_one("en", "ja", "The dog was in the house."),
        "犬が家にいた。"
    );
    assert_eq!(
        translate_one("en", "ja", "The dog is not in the house."),
        "犬が家にいない。"
    );
    assert_eq!(
        translate_one("en", "ja", "The book was in the room."),
        "本が部屋にあった。"
    );
    assert_eq!(
        translate_one("en", "ja", "The book is not in the room."),
        "本が部屋にない。"
    );
    assert_eq!(
        translate_one("ru", "ja", "Собака в доме."),
        "犬が家にいる。"
    );
    assert_eq!(
        translate_one("ru", "ja", "Книга в комнате."),
        "本が部屋にある。"
    );
    assert_eq!(
        translate_one("es", "ja", "El perro está en la casa."),
        "犬が家にいる。"
    );
    assert_eq!(
        translate_one("en", "ja", "The teacher is in the school."),
        "先生が学校にいる。"
    );
    assert_eq!(
        translate_one("en", "ja", "The school is in the village."),
        "学校が村にある。"
    );

    // 3. Reverse: one Japanese `いる` analysis lowers across ALL 6 targets!
    let ja_iru = SentenceAnalysis::read("犬が家にいる。", &ja).expect("reads ja いる");
    assert_eq!(
        ja_iru.realize(&ja, &en, &[]).expect("ja->en"),
        "Dog is in house."
    );
    assert_eq!(
        ja_iru.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Собака в доме."
    );
    assert_eq!(
        ja_iru.realize(&ja, &de, &[]).expect("ja->de"),
        "Hund ist in Haus."
    );
    assert_eq!(
        ja_iru.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Chien est dans maison."
    );
    assert_eq!(
        ja_iru.realize(&ja, &es, &[]).expect("ja->es"),
        "Perro está en casa."
    );
    assert_eq!(
        ja_iru.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Hundo estas en domo."
    );

    // 4. Reverse past & negative Japanese `ある` / `いる` -> EN/RU/ES!
    assert_eq!(
        translate_one("ja", "en", "犬が家にいた。"),
        "Dog was in house."
    );
    assert_eq!(
        translate_one("ja", "en", "犬が家にいない。"),
        "Dog is not in house."
    );
    assert_eq!(
        translate_one("ja", "ru", "本が部屋にある。"),
        "Книга в комнате."
    );
    assert_eq!(
        translate_one("ja", "ru", "本が部屋にあった。"),
        "Книга была в комнате."
    );
    assert_eq!(
        translate_one("ja", "es", "本が部屋にある。"),
        "Libro está en cuarto."
    );
}

#[test]
fn society_and_world_core_transfer_across_seven_languages() {
    assert_eq!(
        translate_one("en", "fr", "The school is in the village."),
        "L'école est dans le village."
    );
    assert_eq!(
        translate_one("en", "fr", "The island is small."),
        "L'île est petite."
    );
    assert_eq!(
        translate_one("en", "de", "The villages are small."),
        "Die Dörfer sind klein."
    );
    assert_eq!(
        translate_one("en", "de", "The mothers are happy."),
        "Die Mütter sind froh."
    );
    assert_eq!(
        translate_one("en", "ru", "The child sees the father."),
        "Ребёнок видит отца."
    );
    assert_eq!(
        translate_one("en", "ru", "The ship is in the sea."),
        "Корабль в море."
    );
    assert_eq!(
        translate_one("en", "es", "The country is big."),
        "El país es grande."
    );
    assert_eq!(
        translate_one("en", "de", "The countries are big."),
        "Die Länder sind groß."
    );
    assert_eq!(
        translate_one("en", "eo", "The teacher is in the school."),
        "La instruisto estas en la lernejo."
    );
}

#[test]
fn wave48_ten_major_living_languages_reach_480_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 480,
        "expected at least 480 built-in languages after Wave 48, got {}",
        languages.len()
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
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "shi",
            cop_aff: "Tigmmi imqqurn.",
            cop_neg: "Tigmmi urd imqqurn.",
            verb_see: "Aydiyi iẓra tigmmi.",
            verb_read: "Azzan iɣra adlisn.",
            verb_neg_see: "Aydiyi urd iẓra tigmmi.",
        },
        WaveCase {
            code: "rif",
            cop_aff: "Taddarth amqran.",
            cop_neg: "Taddarth war amqran.",
            verb_see: "Aqzin itwala taddarth.",
            verb_read: "Ahenjir iqqar taktabt.",
            verb_neg_see: "Aqzin war itwala taddarth.",
        },
        WaveCase {
            code: "gan",
            cop_aff: "Ukli thoi.",
            cop_neg: "Ukli put thoi.",
            verb_see: "Keutsi khonzi ukli.",
            verb_read: "Sieunya thuk syul.",
            verb_neg_see: "Keutsi put khonzi ukli.",
        },
        WaveCase {
            code: "cdo",
            cop_aff: "Chuo duai.",
            cop_neg: "Chuo ngai duai.",
            verb_see: "Keng kang chuo.",
            verb_read: "Niekgiang tuk cyu.",
            verb_neg_see: "Keng ngai kang chuo.",
        },
        WaveCase {
            code: "cjy",
            cop_aff: "Fangz daa.",
            cop_neg: "Fangz peq daa.",
            verb_see: "Gouer kanje fangz.",
            verb_read: "Waawa duq shuben.",
            verb_neg_see: "Gouer peq kanje fangz.",
        },
        WaveCase {
            code: "mnp",
            cop_aff: "Chio dwo.",
            cop_neg: "Chio mbo dwo.",
            verb_see: "Geuzi khong chio.",
            verb_read: "Nuyi teu syubo.",
            verb_neg_see: "Geuzi mbo khong chio.",
        },
        WaveCase {
            code: "dhd",
            cop_aff: "हवेली मोटो.",
            cop_neg: "हवेली कोनै मोटो.",
            verb_see: "गंडक हवेली देखैछै.",
            verb_read: "टाबरियो चोपड़ी पढ़ैछै.",
            verb_neg_see: "गंडक हवेली कोनै देखैछै.",
        },
        WaveCase {
            code: "mtr",
            cop_aff: "मेड़ी बड्डो.",
            cop_neg: "मेड़ी नीं बड्डो.",
            verb_see: "कुतरो मेड़ी जोवै.",
            verb_read: "छोरियो पोथड़ो बांचै.",
            verb_neg_see: "कुतरो मेड़ी नीं जोवै.",
        },
        WaveCase {
            code: "bfy",
            cop_aff: "बखरी बड़.",
            cop_neg: "बखरी नाय बड़.",
            verb_see: "कुकर बखरी देखथेय.",
            verb_read: "बचवा पुस्तकिया पढ़थेय.",
            verb_neg_see: "कुकर बखरी नाय देखथेय.",
        },
        WaveCase {
            code: "bns",
            cop_aff: "अटारी बड़ो.",
            cop_neg: "अटारी नइयाँ बड़ो.",
            verb_see: "कुकराउ अटारी देखतै.",
            verb_read: "मोड़ा किताबिया पढ़तै.",
            verb_neg_see: "कुकराउ अटारी नइयाँ देखतै.",
        },
    ];

    for case in cases {
        let lang = tag(case.code);

        let a_cop = SentenceAnalysis::read(case.cop_aff, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.cop_aff));
        assert_eq!(
            a_cop.realize(&lang, &en, &[]).expect("to en"),
            "House is big."
        );
        assert_eq!(a_cop.realize(&lang, &zh, &[]).expect("to zh"), "房子是大。");

        let a_see = SentenceAnalysis::read(case.verb_see, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.verb_see));
        assert_eq!(a_see.realize(&lang, &zh, &[]).expect("to zh"), "狗看房子。");

        assert_eq!(
            translate_one(case.code, "en", case.cop_neg),
            "House is not big."
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_see),
            "Dog sees house."
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_read),
            "Child reads book."
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_neg_see),
            "Dog does not see house."
        );

        assert_eq!(
            translate_one("en", case.code, "House is big."),
            case.cop_aff
        );
        assert_eq!(
            translate_one("en", case.code, "House is not big."),
            case.cop_neg
        );
        assert_eq!(
            translate_one("en", case.code, "Dog sees house."),
            case.verb_see
        );
        assert_eq!(
            translate_one("en", case.code, "Child reads book."),
            case.verb_read
        );
        assert_eq!(
            translate_one("en", case.code, "Dog does not see house."),
            case.verb_neg_see
        );

        assert_eq!(
            store.detect_language(case.verb_see),
            Some(lang.clone()),
            "auto-detection failed for {} ({:?})",
            case.code,
            case.verb_see
        );
    }
}
