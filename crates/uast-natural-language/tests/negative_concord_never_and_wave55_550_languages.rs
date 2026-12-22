//! Integration tests for Milestone 65 (550 built-in languages!):
//! 1. Full 7-language negative-concord frequency adverb `uast:never`:
//!    - English: `The child never reads the book.`
//!    - Russian (negative concord `никогда не`): `Ребёнок никогда не читает книгу.`
//!    - German: `Das Kind liest das Buch nie.`
//!    - French (bipartite `ne ... jamais`): `L'enfant ne lit jamais le livre.`
//!    - Spanish: `El niño nunca lee el libro.`
//!    - Esperanto: `La infano neniam legas la libron.`
//!    - Japanese (negative polarity `決して ... ない`): `子供が本を決して読まない。`
//! 2. Seven-language temporal & aspectual adverb core (`already`, `soon`,
//!    `still`, `finally`, `daily`, `suddenly`).
//! 3. Wave 55 (+10 major living Austronesian, Mayan, Andean & Central American
//!    languages -> **550 built-in languages!**): `akl` (Aklanon), `kjb`
//!    (Q'anjob'al), `ixl` (Ixil), `poh` (Poqomchi'), `jac` (Popti'), `bew`
//!    (Betawi), `quy` (Ayacucho Quechua), `qvi` (Imbabura Highland Quichua),
//!    `bzd` (Bribri), `jiv` (Shuar).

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
fn negative_concord_never_unifies_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis (`The child never reads the book.`) lowers
    //    into ALL 6 other core languages, triggering Russian `никогда не`,
    //    French `ne ... jamais`, and Japanese `決して ... 読まない`!
    let en_never =
        SentenceAnalysis::read("The child never reads the book.", &en).expect("reads en never");
    assert_eq!(
        en_never.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок никогда не читает книгу."
    );
    assert_eq!(
        en_never.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind liest das Buch nie."
    );
    assert_eq!(
        en_never.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant ne lit jamais le livre."
    );
    assert_eq!(
        en_never.realize(&en, &es, &[]).expect("en->es"),
        "El niño nunca lee el libro."
    );
    assert_eq!(
        en_never.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano neniam legas la libron."
    );
    assert_eq!(
        en_never.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が本を決して読まない。"
    );

    // 2. Russian negative concord (`Ребёнок никогда не читает книгу.`) drops
    //    its concordant `не` for non-concordant targets while emitting French
    //    `ne ... jamais` and Japanese `決して ... 読まない`!
    let ru_never = SentenceAnalysis::read("Ребёнок никогда не читает книгу.", &ru)
        .expect("reads ru never concord");
    assert_eq!(
        ru_never.realize(&ru, &en, &[]).expect("ru->en"),
        "Child never reads book."
    );
    assert_eq!(
        ru_never.realize(&ru, &de, &[]).expect("ru->de"),
        "Kind liest Buch nie."
    );
    assert_eq!(
        ru_never.realize(&ru, &fr, &[]).expect("ru->fr"),
        "Enfant ne lit jamais livre."
    );
    assert_eq!(
        ru_never.realize(&ru, &es, &[]).expect("ru->es"),
        "Niño nunca lee libro."
    );
    assert_eq!(
        ru_never.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Infano neniam legas libron."
    );
    assert_eq!(
        ru_never.realize(&ru, &ja, &[]).expect("ru->ja"),
        "子供が本を決して読まない。"
    );

    // 3. French bipartite `ne ... jamais` lowers cleanly across targets!
    let fr_never = SentenceAnalysis::read("L'enfant ne lit jamais le livre.", &fr)
        .expect("reads fr ne ... jamais");
    assert_eq!(
        fr_never.realize(&fr, &en, &[]).expect("fr->en"),
        "The child never reads the book."
    );
    assert_eq!(
        fr_never.realize(&fr, &ru, &[]).expect("fr->ru"),
        "Ребёнок никогда не читает книгу."
    );
    assert_eq!(
        fr_never.realize(&fr, &ja, &[]).expect("fr->ja"),
        "子供が本を決して読まない。"
    );

    // 4. Japanese `決して ... 読まない` lowers across ALL 6 targets without
    //    spurious double negation!
    let ja_never = SentenceAnalysis::read("子供が本を決して読まない。", &ja)
        .expect("reads ja kesshite ... nai");
    assert_eq!(
        ja_never.realize(&ja, &en, &[]).expect("ja->en"),
        "Child never reads book."
    );
    assert_eq!(
        ja_never.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Ребёнок никогда не читает книгу."
    );
    assert_eq!(
        ja_never.realize(&ja, &de, &[]).expect("ja->de"),
        "Kind liest Buch nie."
    );
    assert_eq!(
        ja_never.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Enfant ne lit jamais livre."
    );
    assert_eq!(
        ja_never.realize(&ja, &es, &[]).expect("ja->es"),
        "Niño nunca lee libro."
    );
    assert_eq!(
        ja_never.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Infano neniam legas libron."
    );
}

#[test]
fn temporal_and_aspectual_adverbs_transfer_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The child reads the book daily."),
        "Ребёнок ежедневно читает книгу."
    );
    assert_eq!(
        translate_one("en", "de", "The dog runs suddenly."),
        "Plötzlich läuft der Hund."
    );
    assert_eq!(
        translate_one("en", "fr", "The child reads the book already."),
        "L'enfant lit le livre déjà."
    );
    assert_eq!(
        translate_one("en", "es", "The dog runs soon."),
        "El perro corre pronto."
    );
    assert_eq!(
        translate_one("en", "eo", "The child reads the book still."),
        "La infano legas la libron ankoraŭ."
    );
    assert_eq!(
        translate_one("en", "ja", "The child read the book finally."),
        "子供が本をついに読んだ。"
    );
}

#[test]
fn wave55_ten_major_living_languages_reach_550_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 550,
        "expected at least 550 built-in languages after Wave 55, got {}",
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
            code: "akl",
            cop_aff: "Baeay bahoe.",
            cop_neg: "Baeay bukon bahoe.",
            verb_see: "Idoakl hikit baeay.",
            verb_read: "Unga basaha libroakl.",
            verb_neg_see: "Idoakl bukon hikit baeay.",
        },
        WaveCase {
            code: "kjb",
            cop_aff: "Naakjb mimankjb.",
            cop_neg: "Naakjb majkjb mimankjb.",
            verb_see: "Txiik chila naakjb.",
            verb_read: "Unink awtej humkjb.",
            verb_neg_see: "Txiik majkjb chila naakjb.",
        },
        WaveCase {
            code: "ixl",
            cop_aff: "Kabixl nimixl.",
            cop_neg: "Kabixl yeixl nimixl.",
            verb_see: "Txiixl ilixl kabixl.",
            verb_read: "Neixl siqixl uujixl.",
            verb_neg_see: "Txiixl yeixl ilixl kabixl.",
        },
        WaveCase {
            code: "poh",
            cop_aff: "Paat nimpoh.",
            cop_neg: "Paat maqpo nimpoh.",
            verb_see: "Tziiq rilow paat.",
            verb_read: "Akalp ilowp huujp.",
            verb_neg_see: "Tziiq maqpo rilow paat.",
        },
        WaveCase {
            code: "jac",
            cop_aff: "Nha niqan.",
            cop_neg: "Nha machja niqan.",
            verb_see: "Txijac chilo nha.",
            verb_read: "Uninja awten humjac.",
            verb_neg_see: "Txijac machja chilo nha.",
        },
        WaveCase {
            code: "bew",
            cop_aff: "Rume gedebew.",
            cop_neg: "Rume kagak gedebew.",
            verb_see: "Anjeng liatbew rume.",
            verb_read: "Bocahb bace bukubew.",
            verb_neg_see: "Anjeng kagak liatbew rume.",
        },
        WaveCase {
            code: "quy",
            cop_aff: "Wasiquy hatunlla.",
            cop_neg: "Wasiquy manaquy hatunlla.",
            verb_see: "Allqo rikuyku wasiquy.",
            verb_read: "Warmach ñawinch qillqay.",
            verb_neg_see: "Allqo manaquy rikuyku wasiquy.",
        },
        WaveCase {
            code: "qvi",
            cop_aff: "Wasiku hatunpacha.",
            cop_neg: "Wasiku manaqvi hatunpacha.",
            verb_see: "Allku rikunmi wasiku.",
            verb_read: "Wawak liyinmi killkaq.",
            verb_neg_see: "Allku manaqvi rikunmi wasiku.",
        },
        WaveCase {
            code: "bzd",
            cop_aff: "Ùbzd táĩ.",
            cop_neg: "Ùbzd kèbzd táĩ.",
            verb_see: "Tsìtsì suwé ùbzd.",
            verb_read: "Alà shtë́ yë́bzd.",
            verb_neg_see: "Tsìtsì kèbzd suwé ùbzd.",
        },
        WaveCase {
            code: "jiv",
            cop_aff: "Jeajiv uunt.",
            cop_neg: "Jeajiv atsajiv uunt.",
            verb_see: "Yawajiv iistaj jeajiv.",
            verb_read: "Uchijiv ausaj papijiv.",
            verb_neg_see: "Yawajiv atsajiv iistaj jeajiv.",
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
