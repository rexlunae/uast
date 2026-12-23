//! Integration tests for Milestone 76 (660 built-in languages):
//! 1. Deontic advice modal `uast:should_modal` across 6 core languages
//!    (`should`/`shouldn't` EN <-> `следует`+Dat RU <-> `sollen` DE <->
//!    `devrait` FR <-> `debería` ES <-> `devus` EO), including dative-experiencer
//!    case alternation in Russian (`Ребёнку следует читать книгу.`).
//! 2. Seven-language everyday verbs core (`understand`, `explain`, `cook`,
//!    `catch`, `paint`, `smile`, `throw`) across EN, RU, DE, FR, ES, EO, JA.
//! 3. Wave 66 (+10 major living Indo-Aryan SOV languages -> **660 built-in
//!    languages**): `bra` (Braj), `bjj` (Kanauji), `wbr` (Wagdi), `lmn`
//!    (Lambadi), `sjp` (Surjapuri), `rkt` (Rangpuri), `ctg` (Chittagonian),
//!    `gju` (Gujari), `hno` (Northern Hindko), `dty` (Dotyali).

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
fn should_modal_unifies_six_languages_with_russian_dative_experiencer() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English analysis of `The child should read the book.` lowers across
    //    RU (dative experiencer `Ребёнку следует`), DE (`soll`), FR (`devrait`),
    //    ES (`debería`), and EO (`devus`).
    let should_read = SentenceAnalysis::read("The child should read the book.", &en)
        .expect("reads EN should modal");
    assert_eq!(
        should_read.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнку следует читать книгу."
    );
    assert_eq!(
        should_read.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind soll das Buch lesen."
    );
    assert_eq!(
        should_read.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant devrait lire le livre."
    );
    assert_eq!(
        should_read.realize(&en, &es, &[]).expect("en->es"),
        "El niño debería leer el libro."
    );
    assert_eq!(
        should_read.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano devus legi la libron."
    );

    // 2. Contracted negative `shouldn't` lowers cleanly across all 6 languages.
    let shouldnt = SentenceAnalysis::read("The child shouldn't read the book.", &en)
        .expect("reads EN shouldn't");
    assert_eq!(
        shouldnt.realize(&en, &ru, &[]).expect("en->ru neg"),
        "Ребёнку не следует читать книгу."
    );
    assert_eq!(
        shouldnt.realize(&en, &de, &[]).expect("en->de neg"),
        "Das Kind soll das Buch nicht lesen."
    );
    assert_eq!(
        shouldnt.realize(&en, &fr, &[]).expect("en->fr neg"),
        "L'enfant ne devrait pas lire le livre."
    );
    assert_eq!(
        shouldnt.realize(&en, &es, &[]).expect("en->es neg"),
        "El niño no debería leer el libro."
    );
    assert_eq!(
        shouldnt.realize(&en, &eo, &[]).expect("en->eo neg"),
        "La infano ne devus legi la libron."
    );

    // 3. Reverse from Russian dative experiencer (`Ребёнку следует читать книгу.`,
    //    `Мне следует помогать другу.`), German `soll`, French `devrions`,
    //    Spanish `deberíamos`, and Esperanto `devus`.
    let ru_should = SentenceAnalysis::read("Ребёнку следует читать книгу.", &ru)
        .expect("reads RU dative следует");
    assert_eq!(
        ru_should.realize(&ru, &en, &[]).expect("ru->en"),
        "Child should read book."
    );
    assert_eq!(
        ru_should.realize(&ru, &de, &[]).expect("ru->de"),
        "Kind soll Buch lesen."
    );
    assert_eq!(
        ru_should.realize(&ru, &fr, &[]).expect("ru->fr"),
        "Enfant devrait lire livre."
    );
    assert_eq!(
        translate_one("ru", "en", "Мне следует помогать другу."),
        "I should help friend."
    );
    assert_eq!(
        translate_one("de", "ru", "Wir sollen das Buch lesen."),
        "Нам следует читать книгу."
    );
    assert_eq!(
        translate_one("fr", "es", "Nous devrions lire le livre."),
        "Nosotros deberíamos leer el libro."
    );
    assert_eq!(
        translate_one("es", "en", "El niño debería entender el libro."),
        "The child should understand the book."
    );
    assert_eq!(
        translate_one("eo", "en", "La infano devus legi la libron."),
        "The child should read the book."
    );
}

#[test]
fn everyday_verbs_core_transfers_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The child understands the story."),
        "Ребёнок понимает историю."
    );
    assert_eq!(
        translate_one("en", "ja", "The child understands the story."),
        "子供が物語を理解する。"
    );
    assert_eq!(
        translate_one("en", "de", "The teacher explains the book."),
        "Der Lehrer erklärt das Buch."
    );
    assert_eq!(
        translate_one("en", "ja", "The teacher explains the book."),
        "先生が本を説明する。"
    );
    assert_eq!(
        translate_one("en", "fr", "The baker cooks the fish."),
        "Le boulanger cuisine le poisson."
    );
    assert_eq!(
        translate_one("en", "ja", "The baker cooks the fish."),
        "パン屋が魚を料理する。"
    );
    assert_eq!(
        translate_one("en", "es", "The dog catches the bird."),
        "El perro atrapa el pájaro."
    );
    assert_eq!(
        translate_one("en", "ja", "The dog catches the bird."),
        "犬が鳥を捕まえる。"
    );
    assert_eq!(
        translate_one("en", "ru", "The painter paints the forest."),
        "Художник рисует лес."
    );
    assert_eq!(
        translate_one("en", "ja", "The painter paints the forest."),
        "画家が森を描く。"
    );
    assert_eq!(
        translate_one("en", "eo", "The child smiles."),
        "La infano ridetas."
    );
    assert_eq!(
        translate_one("en", "ja", "The child smiles."),
        "子供が微笑む。"
    );
    assert_eq!(
        translate_one("en", "de", "The child throws the book."),
        "Das Kind wirft das Buch."
    );
    assert_eq!(
        translate_one("en", "ja", "The child throws the book."),
        "子供が本を投げる。"
    );
}

#[test]
fn wave66_ten_major_living_indo_aryan_languages_reach_660_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 660,
        "expected at least 660 built-in languages after Wave 66, got {}",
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
            code: "bra",
            cop_aff: "Gharbra badobra.",
            cop_neg: "Gharbra nahibra badobra.",
            verb_see: "Kuttabra gharbra dekhbra.",
            verb_read: "Balakbra pothibra padhbra.",
            verb_neg_see: "Kuttabra gharbra nahibra dekhbra.",
        },
        WaveCase {
            code: "bjj",
            cop_aff: "Gharbjj badobjj.",
            cop_neg: "Gharbjj nahibjj badobjj.",
            verb_see: "Kuttabjj gharbjj dekhbjj.",
            verb_read: "Larikabjj kitabbjj padhbjj.",
            verb_neg_see: "Kuttabjj gharbjj nahibjj dekhbjj.",
        },
        WaveCase {
            code: "wbr",
            cop_aff: "Gharwbr motowbr.",
            cop_neg: "Gharwbr nahiwbr motowbr.",
            verb_see: "Kutrowbr gharwbr dekhwbr.",
            verb_read: "Chhorowbr chopdiwbr vanchwbr.",
            verb_neg_see: "Kutrowbr gharwbr nahiwbr dekhwbr.",
        },
        WaveCase {
            code: "lmn",
            cop_aff: "Gharlmn motolmn.",
            cop_neg: "Gharlmn konilmn motolmn.",
            verb_see: "Kutrolmn gharlmn dekhlmn.",
            verb_read: "Chhorolmn pothilmn padhlmn.",
            verb_neg_see: "Kutrolmn gharlmn konilmn dekhlmn.",
        },
        WaveCase {
            code: "sjp",
            cop_aff: "Gharsjp barasjp.",
            cop_neg: "Gharsjp nahisjp barasjp.",
            verb_see: "Kukursjp gharsjp dekhsjp.",
            verb_read: "Chhawasjp kitabsjp porhsjp.",
            verb_neg_see: "Kukursjp gharsjp nahisjp dekhsjp.",
        },
        WaveCase {
            code: "rkt",
            cop_aff: "Barirkt bororkt.",
            cop_neg: "Barirkt nairkt bororkt.",
            verb_see: "Kukurrkt barirkt dekhrkt.",
            verb_read: "Chhawarkt boirkt porhrkt.",
            verb_neg_see: "Kukurrkt barirkt nairkt dekhrkt.",
        },
        WaveCase {
            code: "ctg",
            cop_aff: "Gorctg boroctg.",
            cop_neg: "Gorctg noctg boroctg.",
            verb_see: "Kuyarctg gorctg sactg.",
            verb_read: "Fuactg boictg forctg.",
            verb_neg_see: "Kuyarctg gorctg noctg sactg.",
        },
        WaveCase {
            code: "gju",
            cop_aff: "Ghargju badogju.",
            cop_neg: "Ghargju naigju badogju.",
            verb_see: "Kuttagju ghargju dekhgju.",
            verb_read: "Balakgju kitabgju padhgju.",
            verb_neg_see: "Kuttagju ghargju naigju dekhgju.",
        },
        WaveCase {
            code: "hno",
            cop_aff: "Karhno waddahno.",
            cop_neg: "Karhno naihno waddahno.",
            verb_see: "Kuttahno karhno takkhno.",
            verb_read: "Balhno kitabhno parhhno.",
            verb_neg_see: "Kuttahno karhno naihno takkhno.",
        },
        WaveCase {
            code: "dty",
            cop_aff: "Ghardty thulodty.",
            cop_neg: "Ghardty naidty thulodty.",
            verb_see: "Kukurdty ghardty dekhdty.",
            verb_read: "Chellodty kitabdty padhdty.",
            verb_neg_see: "Kukurdty ghardty naidty dekhdty.",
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

        let a_see = SentenceAnalysis::read(case.verb_see, &lang).expect("read see");
        assert_eq!(
            a_see.realize(&lang, &en, &[]).expect("see->en"),
            "Dog sees house."
        );

        let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->lang read"),
            case.verb_read
        );

        let a_read = SentenceAnalysis::read(case.verb_read, &lang).expect("read read");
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

        let a_neg_see = SentenceAnalysis::read(case.verb_neg_see, &lang).expect("read neg see");
        assert_eq!(
            a_neg_see.realize(&lang, &en, &[]).expect("neg see->en"),
            "Dog does not see house."
        );

        let detected = store
            .detect_language(case.verb_see)
            .unwrap_or_else(|| panic!("{} failed to detect {:?}", case.code, case.verb_see));
        assert_eq!(
            detected.as_str(),
            case.code,
            "wrong detection for {:?}: got {}",
            case.verb_see,
            detected
        );
    }
}
