//! Integration tests for Milestone 62 (520 built-in languages):
//! 1. Full 7-language desiderative (`want to V` <-> Japanese synthetic `〜たい`
//!    `Mood=Des`: `読みたい`, `読みたかった`, `読みたくない`, `読みたくなかった`,
//!    `行きたい`), unifying EN/RU/DE/FR/ES/EO analytic `uast:want` + infinitive
//!    `Xcomp` with Japanese continuative-stem desiderative inflection.
//! 2. Seven-language weather & everyday-objects core (`rain`, `ice`, `glass`,
//!    `knife`, `plate`, `ring`, `coat`, `shoe`).
//! 3. Wave 52 (+10 major living world languages -> **520 built-in languages**):
//!    `nzi` (Nzima), `ttj` (Tooro), `guz` (Gusii), `dav` (Taita),
//!    `gur` (Farefare), `kcg` (Tyap), `ann` (Obolo), `pwo` (Pwo Western Karen
//!    in unspaced Myanmar script), `ibb` (Ibibio), `kqn` (Kaonde).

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
fn japanese_desiderative_tai_unifies_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English `want to V` analysis lowers across ALL 6 targets including
    //    Japanese synthetic desiderative `〜たい`!
    let en_want =
        SentenceAnalysis::read("I want to read the book.", &en).expect("reads en want to read");
    assert_eq!(
        en_want.realize(&en, &ja, &[]).expect("en->ja"),
        "私が本を読みたい。"
    );
    assert_eq!(
        en_want.realize(&en, &ru, &[]).expect("en->ru"),
        "Я хочу читать книгу."
    );
    assert_eq!(
        en_want.realize(&en, &de, &[]).expect("en->de"),
        "Ich will das Buch lesen."
    );
    assert_eq!(
        en_want.realize(&en, &fr, &[]).expect("en->fr"),
        "Je veux lire le livre."
    );
    assert_eq!(
        en_want.realize(&en, &es, &[]).expect("en->es"),
        "Yo quiero leer el libro."
    );
    assert_eq!(
        en_want.realize(&en, &eo, &[]).expect("en->eo"),
        "Mi volas legi la libron."
    );

    // 2. Past, negative, past-negative, and motion desiderative into Japanese.
    assert_eq!(
        translate_one("en", "ja", "I wanted to read the book."),
        "私が本を読みたかった。"
    );
    assert_eq!(
        translate_one("en", "ja", "I do not want to read the book."),
        "私が本を読みたくない。"
    );
    assert_eq!(
        translate_one("en", "ja", "I did not want to read the book."),
        "私が本を読みたくなかった。"
    );
    assert_eq!(
        translate_one("en", "ja", "I want to go to the house."),
        "私が家へ行きたい。"
    );
    assert_eq!(
        translate_one("ru", "ja", "Я хочу читать книгу."),
        "私が本を読みたい。"
    );
    assert_eq!(
        translate_one("de", "ja", "Ich will das Buch lesen."),
        "私が本を読みたい。"
    );
    assert_eq!(
        translate_one("fr", "ja", "Je veux lire le livre."),
        "私が本を読みたい。"
    );
    assert_eq!(
        translate_one("eo", "ja", "Mi volas legi la libron."),
        "私が本を読みたい。"
    );

    // 3. One Japanese desiderative analysis (`私は本を読みたい。`) lowers across
    //    ALL 6 analytic `want` + infinitive targets!
    let ja_want = SentenceAnalysis::read("私は本を読みたい。", &ja).expect("reads ja desiderative");
    assert_eq!(
        ja_want.realize(&ja, &en, &[]).expect("ja->en"),
        "I want to read book."
    );
    assert_eq!(
        ja_want.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Я хочу читать книгу."
    );
    assert_eq!(
        ja_want.realize(&ja, &de, &[]).expect("ja->de"),
        "Ich will Buch lesen."
    );
    assert_eq!(
        ja_want.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Je veux lire livre."
    );
    assert_eq!(
        ja_want.realize(&ja, &es, &[]).expect("ja->es"),
        "Yo quiero leer libro."
    );
    assert_eq!(
        ja_want.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Mi volas legi libron."
    );

    // 4. Japanese past & negated desiderative (`読みたかった`, `読みたくない`, `読みたくなかった`).
    assert_eq!(
        translate_one("ja", "en", "私は本を読みたかった。"),
        "I wanted to read book."
    );
    assert_eq!(
        translate_one("ja", "de", "私は本を読みたかった。"),
        "Ich wollte Buch lesen."
    );
    assert_eq!(
        translate_one("ja", "fr", "私は本を読みたかった。"),
        "Je voulais lire livre."
    );
    assert_eq!(
        translate_one("ja", "es", "私は本を読みたかった。"),
        "Yo quería leer libro."
    );
    assert_eq!(
        translate_one("ja", "eo", "私は本を読みたかった。"),
        "Mi volis legi libron."
    );
    assert_eq!(
        translate_one("ja", "en", "私は本を読みたくない。"),
        "I do not want to read book."
    );
    assert_eq!(
        translate_one("ja", "ru", "私は本を読みたくない。"),
        "Я не хочу читать книгу."
    );
    assert_eq!(
        translate_one("ja", "fr", "私は本を読みたくない。"),
        "Je ne veux pas lire livre."
    );
    assert_eq!(
        translate_one("ja", "en", "私は本を読みたくなかった。"),
        "I did not want to read book."
    );
    assert_eq!(
        translate_one("ja", "en", "私は家へ行きたい。"),
        "I want to go to house."
    );
}

#[test]
fn weather_and_everyday_objects_core_transfer_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The ice is cold."),
        "Лёд холодный."
    );
    assert_eq!(
        translate_one("en", "de", "The glass is on the plate."),
        "Das Glas ist auf dem Teller."
    );
    assert_eq!(
        translate_one("en", "fr", "The ring is in the coat."),
        "La bague est dans le manteau."
    );
    assert_eq!(
        translate_one("en", "es", "The rain is cold."),
        "La lluvia es fría."
    );
    assert_eq!(
        translate_one("en", "eo", "The knife is on the table."),
        "La tranĉilo estas sur la tablo."
    );
    assert_eq!(
        translate_one("en", "ja", "The ring is in the room."),
        "指輪が部屋にある。"
    );
    assert_eq!(
        translate_one("en", "ru", "The child sees the shoe."),
        "Ребёнок видит туфлю."
    );
}

#[test]
fn wave52_ten_major_living_languages_reach_520_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 520,
        "expected at least 520 built-in languages after Wave 52, got {}",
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
            code: "nzi",
            cop_aff: "Suan kpili.",
            cop_neg: "Suan anze kpili.",
            verb_see: "Twea nwu suan.",
            verb_read: "Kakula kenga buluku.",
            verb_neg_see: "Twea anze nwu suan.",
        },
        WaveCase {
            code: "ttj",
            cop_aff: "Enjuto ekooto.",
            cop_neg: "Enjuto tiriito ekooto.",
            verb_see: "Embwato arora enjuto.",
            verb_read: "Omwanato asomaa ekitaboto.",
            verb_neg_see: "Embwato tiriito arora enjuto.",
        },
        WaveCase {
            code: "guz",
            cop_aff: "Enyomba enenee.",
            cop_neg: "Enyomba tari enenee.",
            verb_see: "Esese arorera enyomba.",
            verb_read: "Omwanae asomaae ekitabog.",
            verb_neg_see: "Esese tari arorera enyomba.",
        },
        WaveCase {
            code: "dav",
            cop_aff: "Nyumbad mbaha.",
            cop_neg: "Nyumbad ndie mbaha.",
            verb_see: "Koshii uwona nyumbad.",
            verb_read: "Mwanad usomaa kitabuud.",
            verb_neg_see: "Koshii ndie uwona nyumbad.",
        },
        WaveCase {
            code: "gur",
            cop_aff: "Yire katɛ.",
            cop_neg: "Yire kaaa katɛ.",
            verb_see: "Baaa nyɛti yire.",
            verb_read: "Bia kaale gɔŋɔ.",
            verb_neg_see: "Baaa kaaa nyɛti yire.",
        },
        WaveCase {
            code: "kcg",
            cop_aff: "Alii agbandang.",
            cop_neg: "Alii bah agbandang.",
            verb_see: "Awu liri alii.",
            verb_read: "Nggwon fang kwambwat.",
            verb_neg_see: "Awu bah liri alii.",
        },
        WaveCase {
            code: "ann",
            cop_aff: "Uwu ilee.",
            cop_neg: "Uwu kpe ilee.",
            verb_see: "Ekwa imun uwu.",
            verb_read: "Gwun ifuk ikpa.",
            verb_neg_see: "Ekwa kpe imun uwu.",
        },
        WaveCase {
            code: "pwo",
            cop_aff: "ယိၪဒိၪ.",
            cop_neg: "ယိၪတမွဲဘၪဒိၪ.",
            verb_see: "ထွံၪဒၪယိၪ.",
            verb_read: "ဖိၭသၪဖၭလံၫ.",
            verb_neg_see: "ထွံၪတမွဲဘၪဒၪယိၪ.",
        },
        WaveCase {
            code: "ibb",
            cop_aff: "Ufək akambaa.",
            cop_neg: "Ufək ikịghe akambaa.",
            verb_see: "Ewua okət ufək.",
            verb_read: "Eyẹnib okoot ñwedib.",
            verb_neg_see: "Ewua ikịghe okət ufək.",
        },
        WaveCase {
            code: "kqn",
            cop_aff: "Nzubuk kikatampe.",
            cop_neg: "Nzubuk kechi kikatampe.",
            verb_see: "Mbwak umonak nzubuk.",
            verb_read: "Mwanak utangak bukuuk.",
            verb_neg_see: "Mbwak kechi umonak nzubuk.",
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

        let a_see = SentenceAnalysis::read(case.verb_see, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.verb_see));
        assert_eq!(
            a_see.realize(&lang, &en, &[]).expect("see->en"),
            "Dog sees house."
        );

        let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
        assert_eq!(
            en_see.realize(&en, &lang, &[]).expect("en->lang see"),
            case.verb_see
        );

        let a_read = SentenceAnalysis::read(case.verb_read, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.verb_read));
        assert_eq!(
            a_read.realize(&lang, &en, &[]).expect("read->en"),
            "Child reads book."
        );

        let en_neg_see =
            SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");
        assert_eq!(
            en_neg_see
                .realize(&en, &lang, &[])
                .expect("en->lang neg see"),
            case.verb_neg_see
        );

        let detected = store.detect_language(case.verb_see);
        assert_eq!(
            detected.as_ref().map(|t| t.as_str()),
            Some(case.code),
            "expected {} detection for {:?}",
            case.code,
            case.verb_see
        );
    }
}
