//! Integration tests for Milestone 57:
//! 1. Japanese action-location postposition `で` (`uast:in`) and ablative
//!    postposition `から` (`uast:from`) unified across all seven core languages
//!    (EN/RU/DE/FR/ES/EO/JA), while preserving `である` copula predicates,
//!    clausal `から` (`because`/`after`), and honest refusal of copular
//!    locatives into Japanese (`*犬は家でだ`).
//! 2. Seven-language household & nature core (`uast:cup`, `uast:chair`,
//!    `uast:wall`, `uast:grass`, `uast:bird`, `uast:fish`, `uast:leaf`,
//!    `uast:cloud`), including Russian `стул`->`стулья`, `лист`->`листья`,
//!    German `Stühle`/`Wände`/`Vögel`/`Blätter`, French `l'herbe` (*h muet*)
//!    and `l'oiseau`/`les oiseaux`, and Spanish `pez`->`peces`.
//! 3. Wave 47 (+10 major living world languages -> **470 built-in languages**
//!    representing 140M+ speakers):
//!    `wuu` (Wu Chinese), `hak` (Hakka Chinese), `tzm` (Central Atlas Tamazight),
//!    `quz` (Cusco Quechua), `frr` (Northern Frisian), `ewo` (Ewondo),
//!    `cgg` (Chiga), `mer` (Meru), `teo` (Teso), `gcf` (Guadeloupean Creole).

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
fn japanese_locative_de_and_ablative_kara_unify_all_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis with `in` + action verb lowers across ALL 6 targets including JA `で`!
    let play = SentenceAnalysis::read("The child plays in the garden.", &en)
        .expect("reads en locative action");
    assert_eq!(
        play.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок играет в саду."
    );
    assert_eq!(
        play.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind spielt im Garten."
    );
    assert_eq!(
        play.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant joue dans le jardin."
    );
    assert_eq!(
        play.realize(&en, &es, &[]).expect("en->es"),
        "El niño juega en el jardín."
    );
    assert_eq!(
        play.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano ludas en la ĝardeno."
    );
    assert_eq!(
        play.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が庭で遊ぶ。"
    );

    // 2. One English analysis with `from` lowers across ALL 6 targets including JA `から`!
    let from_house =
        SentenceAnalysis::read("The dog comes from the house.", &en).expect("reads en ablative");
    assert_eq!(
        from_house.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака приходит из дома."
    );
    assert_eq!(
        from_house.realize(&en, &de, &[]).expect("en->de"),
        "Der Hund kommt aus dem Haus."
    );
    assert_eq!(
        from_house.realize(&en, &fr, &[]).expect("en->fr"),
        "Le chien vient de la maison."
    );
    assert_eq!(
        from_house.realize(&en, &es, &[]).expect("en->es"),
        "El perro viene de la casa."
    );
    assert_eq!(
        from_house.realize(&en, &eo, &[]).expect("en->eo"),
        "La hundo venas el la domo."
    );
    assert_eq!(
        from_house.realize(&en, &ja, &[]).expect("en->ja"),
        "犬が家から来る。"
    );

    // 3. Reverse: one Japanese `で` analysis lowers cleanly across ALL 6 targets!
    let ja_de =
        SentenceAnalysis::read("子供が庭で遊ぶ。", &ja).expect("reads ja action-location で");
    assert_eq!(
        ja_de.realize(&ja, &en, &[]).expect("ja->en"),
        "Child plays in garden."
    );
    assert_eq!(
        ja_de.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Ребёнок играет в саду."
    );
    assert_eq!(
        ja_de.realize(&ja, &de, &[]).expect("ja->de"),
        "Kind spielt in Garten."
    );
    assert_eq!(
        ja_de.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Enfant joue dans jardin."
    );
    assert_eq!(
        ja_de.realize(&ja, &es, &[]).expect("ja->es"),
        "Niño juega en jardín."
    );
    assert_eq!(
        ja_de.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Infano ludas en ĝardeno."
    );

    // 4. Reverse: one Japanese ablative `から` analysis lowers cleanly across ALL 6 targets!
    let ja_kara = SentenceAnalysis::read("犬が家から来る。", &ja).expect("reads ja ablative から");
    assert_eq!(
        ja_kara.realize(&ja, &en, &[]).expect("ja->en"),
        "Dog comes from house."
    );
    assert_eq!(
        ja_kara.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Собака приходит из дома."
    );
    assert_eq!(
        ja_kara.realize(&ja, &de, &[]).expect("ja->de"),
        "Hund kommt aus Haus."
    );
    assert_eq!(
        ja_kara.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Chien vient de maison."
    );
    assert_eq!(
        ja_kara.realize(&ja, &es, &[]).expect("ja->es"),
        "Perro viene de casa."
    );
    assert_eq!(
        ja_kara.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Hundo venas el domo."
    );

    // 5. Honest refusal: copular locative ("The dog is in the house.") must NOT
    //    emit ungrammatical Japanese `*犬が家でだ。`.
    let cop_loc = SentenceAnalysis::read("The dog is in the house.", &en).expect("reads cop loc");
    assert!(
        cop_loc.realize(&en, &ja, &[]).is_err(),
        "copular locative must not lower to Japanese action-location で"
    );
}

#[test]
fn household_and_nature_core_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // One English analysis (`bird` + `fly` + `cloud`) lowers across ALL 6 targets!
    let bird = SentenceAnalysis::read("The bird flies.", &en).expect("reads en bird");
    assert_eq!(
        bird.realize(&en, &ru, &[]).expect("en->ru"),
        "Птица летает."
    );
    assert_eq!(
        bird.realize(&en, &de, &[]).expect("en->de"),
        "Der Vogel fliegt."
    );
    assert_eq!(
        bird.realize(&en, &fr, &[]).expect("en->fr"),
        "L'oiseau vole."
    );
    assert_eq!(
        bird.realize(&en, &es, &[]).expect("en->es"),
        "El pájaro vuela."
    );
    assert_eq!(
        bird.realize(&en, &eo, &[]).expect("en->eo"),
        "La birdo flugas."
    );
    assert_eq!(bird.realize(&en, &ja, &[]).expect("en->ja"), "鳥が飛ぶ。");

    // Irregular plurals & morphology across all 7 languages.
    assert_eq!(
        translate_one("en", "fr", "The grass is warm."),
        "L'herbe est chaude."
    );
    assert_eq!(
        translate_one("en", "ru", "The grass is warm."),
        "Трава тёплая."
    );
    assert_eq!(
        translate_one("en", "ru", "The chairs are old."),
        "Стулья старые."
    );
    assert_eq!(
        translate_one("en", "ru", "The leaves are small."),
        "Листья маленькие."
    );
    assert_eq!(
        translate_one("en", "de", "The leaves are small."),
        "Die Blätter sind klein."
    );
    assert_eq!(
        translate_one("en", "de", "The walls are high."),
        "Die Wände sind hoch."
    );
    assert_eq!(
        translate_one("en", "de", "The birds are small."),
        "Die Vögel sind klein."
    );
    assert_eq!(
        translate_one("en", "fr", "The birds are small."),
        "Les oiseaux sont petits."
    );
    assert_eq!(
        translate_one("en", "es", "The grass is warm."),
        "La hierba es cálida."
    );
    assert_eq!(
        translate_one("en", "es", "The clouds are dark."),
        "Las nubes son oscuras."
    );
    assert_eq!(
        translate_one("en", "eo", "The cup is warm."),
        "La taso estas varma."
    );
    assert_eq!(translate_one("ja", "en", "草は暖かい。"), "Grass is warm.");
    assert_eq!(translate_one("ja", "en", "雲は高い。"), "Cloud is high.");
}

#[test]
fn wave47_ten_major_living_languages_reach_470_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 470,
        "expected at least 470 built-in languages after Wave 47, got {}",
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
            code: "wuu",
            cop_aff: "Vaungzy doo.",
            cop_neg: "Vaungzy veq doo.",
            verb_see: "Keu khoe vaungzy.",
            verb_read: "Siaaunan doq su.",
            verb_neg_see: "Keu veq khoe vaungzy.",
        },
        WaveCase {
            code: "hak",
            cop_aff: "Vuk thai.",
            cop_neg: "Vuk m̀ thai.",
            verb_see: "Kiéu khon vuk.",
            verb_read: "Sengìn thu̍k sû.",
            verb_neg_see: "Kiéu m̀ khon vuk.",
        },
        WaveCase {
            code: "tzm",
            cop_aff: "Taddart ameqqran.",
            cop_neg: "Taddart ur ameqqran.",
            verb_see: "Aydi izra taddart.",
            verb_read: "Arba iqra adlis.",
            verb_neg_see: "Aydi ur izra taddart.",
        },
        WaveCase {
            code: "quz",
            cop_aff: "Wasicha hatuchaq.",
            cop_neg: "Wasicha manan hatuchaq.",
            verb_see: "Alqo wasicha qhawan.",
            verb_read: "Erqe qelqa leeyan.",
            verb_neg_see: "Alqo wasicha manan qhawan.",
        },
        WaveCase {
            code: "frr",
            cop_aff: "Hüs grat.",
            cop_neg: "Hüs ei grat.",
            verb_see: "Hünj sjocht hüs.",
            verb_read: "Kint leest bük.",
            verb_neg_see: "Hünj ei sjocht hüs.",
        },
        WaveCase {
            code: "ewo",
            cop_aff: "Ndá anen.",
            cop_neg: "Ndá kig anen.",
            verb_see: "Mvu ayen ndá.",
            verb_read: "Mon alan kalara.",
            verb_neg_see: "Mvu kig ayen ndá.",
        },
        WaveCase {
            code: "cgg",
            cop_aff: "Enjubo nkuru.",
            cop_neg: "Enjubo tindii nkuru.",
            verb_see: "Ekibwa areeba enjubo.",
            verb_read: "Omwere ashomera ebaruha.",
            verb_neg_see: "Ekibwa tindii areeba enjubo.",
        },
        WaveCase {
            code: "mer",
            cop_aff: "Nyomba munene.",
            cop_neg: "Nyomba tii munene.",
            verb_see: "Gui akuona nyomba.",
            verb_read: "Kaana akuthoma ibuku.",
            verb_neg_see: "Gui tii akuona nyomba.",
        },
        WaveCase {
            code: "teo",
            cop_aff: "Etogo epol.",
            cop_neg: "Etogo mam epol.",
            verb_see: "Ekingok eanyuni etogo.",
            verb_read: "Ikoku esiomi eitabo.",
            verb_neg_see: "Ekingok mam eanyuni etogo.",
        },
        WaveCase {
            code: "gcf",
            cop_aff: "Kaz gwan.",
            cop_neg: "Kaz poko gwan.",
            verb_see: "Chyen vwè kaz.",
            verb_read: "Tizanfan liyi livr.",
            verb_neg_see: "Chyen poko vwè kaz.",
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
