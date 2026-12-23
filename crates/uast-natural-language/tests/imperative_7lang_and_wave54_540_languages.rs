//! Integration tests for Milestone 64 (540 built-in languages):
//! 1. Full 7-language imperatives (`Mood=Imp`) — BOTH affirmative and negative
//!    (prohibitive) — including Japanese plain imperative (`本を読め！`,
//!    `林檎を食べろ！`, `ドアを開けろ！`, `家へ行け！`) and prohibitive
//!    (`本を読むな！`, `林檎を食べるな！`, `ドアを開けるな！`), English
//!    negative imperative `do`-support (`Do not read the book!`), and Spanish
//!    negative subjunctive imperative (`No leas el libro!`, `No comas la
//!    manzana!`, `No abras la puerta!`).
//! 2. Seven-language household & craft core (`floor`, `roof`, `lamp`, `pillow`,
//!    `mirror`, `box`, `bag`, `bell`).
//! 3. Wave 54 (+10 major living Sino-Tibetan & Americas languages -> **540
//!    built-in languages**): `lhu` (Lahu), `ahk` (Akha), `miq` (Miskito),
//!    `cni` (Asháninka), `agr` (Aguaruna), `gym` (Ngäbere), `yrl` (Nheengatu),
//!    `quh` (South Bolivian Quechua), `ayr` (Central Aymara), `gug`
//!    (Paraguayan Guaraní).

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
fn affirmative_and_negative_imperatives_unify_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English affirmative imperative lowers across ALL 6 targets
    //    including Japanese Godan (`読め`), Ichidan (`食べろ`/`開けろ`), and `行く` (`行け`)!
    let en_imp = SentenceAnalysis::read("Read the book!", &en).expect("reads en imp");
    assert_eq!(en_imp.realize(&en, &ja, &[]).expect("en->ja"), "本を読め！");
    assert_eq!(
        en_imp.realize(&en, &ru, &[]).expect("en->ru"),
        "Читай книгу!"
    );
    assert_eq!(
        en_imp.realize(&en, &de, &[]).expect("en->de"),
        "Lies das Buch!"
    );
    assert_eq!(
        en_imp.realize(&en, &fr, &[]).expect("en->fr"),
        "Lis le livre!"
    );
    assert_eq!(
        en_imp.realize(&en, &es, &[]).expect("en->es"),
        "Lee el libro!"
    );
    assert_eq!(
        en_imp.realize(&en, &eo, &[]).expect("en->eo"),
        "Legu la libron!"
    );

    assert_eq!(
        translate_one("en", "ja", "Eat the apple!"),
        "りんごを食べろ！"
    );
    assert_eq!(translate_one("en", "ja", "Open the door!"), "戸を開けろ！");

    // 2. One English negative imperative (`Do not read the book!`) lowers across
    //    ALL 6 targets including Japanese prohibitive (`本を読むな！`) and
    //    Spanish subjunctive prohibitive (`No leas el libro!`)!
    let en_neg_imp =
        SentenceAnalysis::read("Do not read the book!", &en).expect("reads en neg imp");
    assert_eq!(
        en_neg_imp.realize(&en, &ja, &[]).expect("en->ja neg imp"),
        "本を読むな！"
    );
    assert_eq!(
        en_neg_imp.realize(&en, &ru, &[]).expect("en->ru neg imp"),
        "Не читай книгу!"
    );
    assert_eq!(
        en_neg_imp.realize(&en, &de, &[]).expect("en->de neg imp"),
        "Lies das Buch nicht!"
    );
    assert_eq!(
        en_neg_imp.realize(&en, &fr, &[]).expect("en->fr neg imp"),
        "Ne lis pas le livre!"
    );
    assert_eq!(
        en_neg_imp.realize(&en, &es, &[]).expect("en->es neg imp"),
        "No leas el libro!"
    );
    assert_eq!(
        en_neg_imp.realize(&en, &eo, &[]).expect("en->eo neg imp"),
        "Ne legu la libron!"
    );

    assert_eq!(
        translate_one("en", "ja", "Do not eat the apple!"),
        "りんごを食べるな！"
    );
    assert_eq!(
        translate_one("en", "es", "Do not open the door!"),
        "No abras la puerta!"
    );

    // 3. One Japanese affirmative imperative (`本を読め！`) lowers across ALL 6 targets!
    let ja_imp = SentenceAnalysis::read("本を読め！", &ja).expect("reads ja imp");
    assert_eq!(ja_imp.realize(&ja, &en, &[]).expect("ja->en"), "Read book!");
    assert_eq!(
        ja_imp.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Читай книгу!"
    );
    assert_eq!(ja_imp.realize(&ja, &de, &[]).expect("ja->de"), "Lies Buch!");
    assert_eq!(ja_imp.realize(&ja, &fr, &[]).expect("ja->fr"), "Lis livre!");
    assert_eq!(ja_imp.realize(&ja, &es, &[]).expect("ja->es"), "Lee libro!");
    assert_eq!(
        ja_imp.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Legu libron!"
    );

    // 4. One Japanese negative prohibitive (`本を読むな！`) lowers across ALL 6 targets!
    let ja_neg_imp = SentenceAnalysis::read("本を読むな！", &ja).expect("reads ja neg imp");
    assert_eq!(
        ja_neg_imp.realize(&ja, &en, &[]).expect("ja->en neg imp"),
        "Do not read book!"
    );
    assert_eq!(
        ja_neg_imp.realize(&ja, &ru, &[]).expect("ja->ru neg imp"),
        "Не читай книгу!"
    );
    assert_eq!(
        ja_neg_imp.realize(&ja, &de, &[]).expect("ja->de neg imp"),
        "Lies Buch nicht!"
    );
    assert_eq!(
        ja_neg_imp.realize(&ja, &fr, &[]).expect("ja->fr neg imp"),
        "Ne lis pas livre!"
    );
    assert_eq!(
        ja_neg_imp.realize(&ja, &es, &[]).expect("ja->es neg imp"),
        "No leas libro!"
    );
    assert_eq!(
        ja_neg_imp.realize(&ja, &eo, &[]).expect("ja->eo neg imp"),
        "Ne legu libron!"
    );

    // 5. Spanish negative subjunctive imperative (`No leas el libro!`) parses
    //    as `Mood=Imp` + negation and lowers cleanly across targets!
    let es_neg_imp =
        SentenceAnalysis::read("No leas el libro!", &es).expect("reads es neg subj imp");
    assert_eq!(
        es_neg_imp.realize(&es, &en, &[]).expect("es->en neg imp"),
        "Do not read the book!"
    );
    assert_eq!(
        es_neg_imp.realize(&es, &ja, &[]).expect("es->ja neg imp"),
        "本を読むな！"
    );
    assert_eq!(
        es_neg_imp.realize(&es, &de, &[]).expect("es->de neg imp"),
        "Lies das Buch nicht!"
    );
}

#[test]
fn household_and_craft_core_transfer_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The lamp is on the table."),
        "Лампа на столе."
    );
    assert_eq!(
        translate_one("en", "de", "The box is under the pillow."),
        "Die Kiste ist unter dem Kissen."
    );
    assert_eq!(
        translate_one("en", "fr", "The mirror is on the wall."),
        "Le miroir est sur le mur."
    );
    assert_eq!(
        translate_one("en", "es", "The bag is on the floor."),
        "La bolsa está sobre el suelo."
    );
    assert_eq!(
        translate_one("en", "eo", "The bell is on the roof."),
        "La sonorilo estas sur la tegmento."
    );
    assert_eq!(
        translate_one("en", "ja", "The box is in the room."),
        "箱が部屋にある。"
    );
    assert_eq!(
        translate_one("en", "ru", "The roof is red."),
        "Крыша красная."
    );
}

#[test]
fn wave54_ten_major_living_languages_reach_540_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 540,
        "expected at least 540 built-in languages after Wave 54, got {}",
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
            code: "lhu",
            cop_aff: "Yeh lon.",
            cop_neg: "Yeh malhu lon.",
            verb_see: "Hpui maw yeh.",
            verb_read: "Yachaw gaw liqlhu.",
            verb_neg_see: "Hpui malhu maw yeh.",
        },
        WaveCase {
            code: "ahk",
            cop_aff: "Nym hui.",
            cop_neg: "Nym maahk hui.",
            verb_see: "Akui mɔ̀ nym.",
            verb_read: "Zahka gɔ̀ sahn.",
            verb_neg_see: "Akui maahk mɔ̀ nym.",
        },
        WaveCase {
            code: "miq",
            cop_aff: "Utla tara.",
            cop_neg: "Utla apia tara.",
            verb_see: "Yul kaik utla.",
            verb_read: "Tuktan aisikaik wauhtaya.",
            verb_neg_see: "Yul apia kaik utla.",
        },
        WaveCase {
            code: "cni",
            cop_aff: "Pankotsi antaro.",
            cop_neg: "Pankotsi teecni antaro.",
            verb_see: "Otsiti neero pankotsi.",
            verb_read: "Enaneki ñaanat sanankenari.",
            verb_neg_see: "Otsiti teecni neero pankotsi.",
        },
        WaveCase {
            code: "agr",
            cop_aff: "Jega muun.",
            cop_neg: "Jega atsa muun.",
            verb_see: "Yawaa wain jega.",
            verb_read: "Uchi ausat papig.",
            verb_neg_see: "Yawaa atsa wain jega.",
        },
        WaveCase {
            code: "gym",
            cop_aff: "Jugu krire.",
            cop_neg: "Jugu ñakare krire.",
            verb_see: "Nugro tuai jugu.",
            verb_read: "Ngäbä mikai tikwe.",
            verb_neg_see: "Nugro ñakare tuai jugu.",
        },
        WaveCase {
            code: "yrl",
            cop_aff: "Uka turusu.",
            cop_neg: "Uka ntiyrl turusu.",
            verb_see: "Yawara maã uka.",
            verb_read: "Kurumi leru papera.",
            verb_neg_see: "Yawara ntiyrl maã uka.",
        },
        WaveCase {
            code: "quh",
            cop_aff: "Wasin jatun.",
            cop_neg: "Wasin manaquh jatun.",
            verb_see: "Alqu qhawariy wasin.",
            verb_read: "Wawaq ñawiriy qillqaq.",
            verb_neg_see: "Alqu manaquh qhawariy wasin.",
        },
        WaveCase {
            code: "ayr",
            cop_aff: "Utaxa jachaxa.",
            cop_neg: "Utaxa janiayr jachaxa.",
            verb_see: "Anokara uñjta utaxa.",
            verb_read: "Wawaxa ullaña pankaxa.",
            verb_neg_see: "Anokara janiayr uñjta utaxa.",
        },
        WaveCase {
            code: "gug",
            cop_aff: "Ogapy tuichaitéva.",
            cop_neg: "Ogapy ndahaʼéi tuichaitéva.",
            verb_see: "Jaguaru ohechava ogapy.",
            verb_read: "Mitãmi omoñeʼẽ arandukami.",
            verb_neg_see: "Jaguaru ndahaʼéi ohechava ogapy.",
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

        let en_cop_neg = SentenceAnalysis::read("The house is not big.", &en).expect("en cop neg");
        assert_eq!(
            en_cop_neg.realize(&en, &lang, &[]).expect("en->lang neg"),
            case.cop_neg
        );

        let a_cop_neg = SentenceAnalysis::read(case.cop_neg, &lang).expect("read neg");
        assert_eq!(
            a_cop_neg.realize(&lang, &en, &[]).expect("neg->en"),
            "House is not big."
        );

        let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
        assert_eq!(
            en_see.realize(&en, &lang, &[]).expect("en->lang see"),
            case.verb_see
        );

        let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->lang read"),
            case.verb_read
        );

        let en_neg_see =
            SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");
        assert_eq!(
            en_neg_see
                .realize(&en, &lang, &[])
                .expect("en->lang neg see"),
            case.verb_neg_see
        );

        let detected = store.detect_language(case.verb_see).unwrap_or_else(|| {
            panic!(
                "expected {} auto-detection for {:?}",
                case.code, case.verb_see
            )
        });
        assert_eq!(
            detected.as_str(),
            case.code,
            "auto-detection mismatch for {:?}",
            case.verb_see
        );
    }
}
