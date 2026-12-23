//! Integration tests for Milestone 74 (640 built-in languages):
//! 1. Unambiguous subject-attached prepositional `Nmod` modifiers across all
//!    7 core languages (`en`, `ru`, `de`, `fr`, `es`, `eo`, `ja`), including
//!    Japanese compound adnominal particles (`での`/`からの`/`との`), while
//!    keeping Russian bare locative predicates (`Книга на столе.`) intact.
//! 2. Seven-language anatomy & body-parts core (`ear`, `mouth`, `foot`,
//!    `tooth`, `tail`, `finger`, `shoulder`, `neck`).
//! 3. Wave 64 (+10 living Sino-Tibetan languages -> **640 built-in languages**):
//!    `kjp` (Pwo Eastern Karen), `blk` (Pa'o Karen), `rki` (Rakhine), `cfm`
//!    (Falam Chin), `tcz` (Thado Chin), `njm` (Angami Naga), `njo` (Ao Naga),
//!    `nsm` (Sumi Naga), `nmf` (Tangkhul Naga), `njh` (Lotha Naga).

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
fn subject_attached_prepositional_nmod_unifies_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis of `The silence in the forest is strong.` lowers
    //    across ALL 6 other core languages — including Japanese `森での静けさが強い。`.
    let silence_in_forest = SentenceAnalysis::read("The silence in the forest is strong.", &en)
        .expect("reads EN subject-attached in-Nmod");
    assert_eq!(
        silence_in_forest.realize(&en, &ru, &[]).expect("en->ru"),
        "Тишина в лесу сильная."
    );
    assert_eq!(
        silence_in_forest.realize(&en, &de, &[]).expect("en->de"),
        "Die Stille im Wald ist stark."
    );
    assert_eq!(
        silence_in_forest.realize(&en, &fr, &[]).expect("en->fr"),
        "Le silence dans la forêt est fort."
    );
    assert_eq!(
        silence_in_forest.realize(&en, &es, &[]).expect("en->es"),
        "El silencio en el bosque es fuerte."
    );
    assert_eq!(
        silence_in_forest.realize(&en, &eo, &[]).expect("en->eo"),
        "La silento en la arbaro estas forta."
    );
    assert_eq!(
        silence_in_forest.realize(&en, &ja, &[]).expect("en->ja"),
        "森での静けさが強い。"
    );

    // 2. Single Russian analysis (`Книга на столе красная.`) lowers to EN, DE, FR, ES, EO,
    //    while bare Russian locative predicate (`Книга на столе.`) stays a locative predicate!
    let ru_book_on_table = SentenceAnalysis::read("Книга на столе красная.", &ru)
        .expect("reads RU subject-attached on-Nmod");
    assert_eq!(
        ru_book_on_table.realize(&ru, &en, &[]).expect("ru->en"),
        "Book on table is red."
    );
    assert_eq!(
        ru_book_on_table.realize(&ru, &de, &[]).expect("ru->de"),
        "Buch auf Tisch ist rot."
    );
    assert_eq!(
        ru_book_on_table.realize(&ru, &fr, &[]).expect("ru->fr"),
        "Livre sur table est rouge."
    );
    assert_eq!(
        ru_book_on_table.realize(&ru, &es, &[]).expect("ru->es"),
        "Libro sobre mesa es rojo."
    );
    assert_eq!(
        ru_book_on_table.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Libro sur tablo estas ruĝa."
    );
    assert_eq!(
        translate_one("ru", "en", "Книга на столе."),
        "Book is on table."
    );

    // 3. German (`Das Buch auf dem Tisch ist rot.`), French (`Le chien dans le
    //    jardin court.`), Spanish (`El café sin azúcar es amargo.`), Esperanto
    //    (`La pano por la infano estas varma.`), and cross-case `de -> ru`.
    assert_eq!(
        translate_one("de", "ru", "Das Buch auf dem Tisch ist rot."),
        "Книга на столе красная."
    );
    assert_eq!(
        translate_one("de", "en", "Der Hund im Garten läuft."),
        "The dog in the garden runs."
    );
    assert_eq!(
        translate_one("fr", "ja", "Le chien dans le jardin court."),
        "庭での犬が走る。"
    );
    assert_eq!(
        translate_one("es", "ru", "El café sin azúcar es amargo."),
        "Кофе без сахара горький."
    );
    assert_eq!(
        translate_one("eo", "ru", "La pano por la infano estas varma."),
        "Хлеб для ребёнка тёплый."
    );

    // 4. Bidirectional Japanese compound adnominal particles (`での`, `からの`, `との`).
    assert_eq!(
        translate_one("ja", "en", "森での静けさが強い。"),
        "Silence in forest is strong."
    );
    assert_eq!(
        translate_one("ja", "ru", "森での静けさが強い。"),
        "Тишина в лесу сильная."
    );
    assert_eq!(
        translate_one("en", "ja", "The letter from the friend is long."),
        "友達からの手紙が長い。"
    );
    assert_eq!(
        translate_one("ja", "ru", "森からの蜂蜜が甘い。"),
        "Мёд из леса сладкий."
    );
    assert_eq!(
        translate_one("ja", "en", "森からの蜂蜜が甘い。"),
        "Honey from forest is sweet."
    );
    assert_eq!(
        translate_one("en", "ja", "The child with the dog runs."),
        "犬との子供が走る。"
    );
    assert_eq!(
        translate_one("ja", "en", "犬との子供が走る。"),
        "Child with dog runs."
    );
}

#[test]
fn anatomy_core_transfers_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The dog's tail is long."),
        "Хвост собаки длинный."
    );
    assert_eq!(
        translate_one("en", "ja", "The dog's tail is long."),
        "犬の尻尾が長い。"
    );
    assert_eq!(
        translate_one("en", "de", "The wolf's tooth is sharp."),
        "Der Zahn von dem Wolf ist scharf."
    );
    assert_eq!(
        translate_one("en", "fr", "The child's ear is small."),
        "L'oreille de l'enfant est petite."
    );
    assert_eq!(
        translate_one("en", "es", "The finger is thin."),
        "El dedo es delgado."
    );
    assert_eq!(
        translate_one("en", "eo", "The shoulder is strong."),
        "La ŝultro estas forta."
    );
    assert_eq!(
        translate_one("en", "ru", "The foot is cold."),
        "Стопа холодная."
    );
    assert_eq!(
        translate_one("en", "ja", "The mouth is small."),
        "口が小さい。"
    );
    assert_eq!(
        translate_one("en", "de", "The neck is long."),
        "Der Hals ist lang."
    );
}

#[test]
fn wave64_ten_major_living_sino_tibetan_languages_reach_640_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 640,
        "expected at least 640 built-in languages after Wave 64, got {}",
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
            code: "kjp",
            cop_aff: "Yingkjp duakjp.",
            cop_neg: "Yingkjp lekjp duakjp.",
            verb_see: "Twikjp dangkjp yingkjp.",
            verb_read: "Phokjp pakkjp likkjp.",
            verb_neg_see: "Twikjp lekjp dangkjp yingkjp.",
        },
        WaveCase {
            code: "blk",
            cop_aff: "Lamblk tanblk.",
            cop_neg: "Lamblk tablk tanblk.",
            verb_see: "Twiblk htiblk lamblk.",
            verb_read: "Lolblk hoblk likblk.",
            verb_neg_see: "Twiblk tablk htiblk lamblk.",
        },
        WaveCase {
            code: "rki",
            cop_aff: "Aingrki krirki.",
            cop_neg: "Aingrki marki krirki.",
            verb_see: "Khwirki aingrki mrangrki.",
            verb_read: "Kalerki saokrki phatrki.",
            verb_neg_see: "Khwirki aingrki marki mrangrki.",
        },
        WaveCase {
            code: "cfm",
            cop_aff: "Inncfm tumcfm.",
            cop_neg: "Inncfm locfm tumcfm.",
            verb_see: "Uicocfm inncfm hmucfm.",
            verb_read: "Naucfm caukcfm siarcfm.",
            verb_neg_see: "Uicocfm inncfm locfm hmucfm.",
        },
        WaveCase {
            code: "tcz",
            cop_aff: "Intcz lentcz.",
            cop_neg: "Intcz potcz lentcz.",
            verb_see: "Uitcz intcz mutcz.",
            verb_read: "Chapangtcz lekhatcz simtcz.",
            verb_neg_see: "Uitcz intcz potcz mutcz.",
        },
        WaveCase {
            code: "njm",
            cop_aff: "Kinjm zhanjm.",
            cop_neg: "Kinjm monjm zhanjm.",
            verb_see: "Tefunjm kinjm ngunjm.",
            verb_read: "Nienjm lesunjm phrinjm.",
            verb_neg_see: "Tefunjm kinjm monjm ngunjm.",
        },
        WaveCase {
            code: "njo",
            cop_aff: "Kinjo tulenjo.",
            cop_neg: "Kinjo manjo tulenjo.",
            verb_see: "Azunjo kinjo ngunjo.",
            verb_read: "Tanurnjo kaketnjo zunganjo.",
            verb_neg_see: "Azunjo kinjo manjo ngunjo.",
        },
        WaveCase {
            code: "nsm",
            cop_aff: "Akinsm kizhansm.",
            cop_neg: "Akinsm monsm kizhansm.",
            verb_see: "Atsunsm akinsm itunsm.",
            verb_read: "Itilinsm kakunsm phinsm.",
            verb_neg_see: "Atsunsm akinsm monsm itunsm.",
        },
        WaveCase {
            code: "nmf",
            cop_aff: "Shimnmf khakanmf.",
            cop_neg: "Shimnmf manmf khakanmf.",
            verb_see: "Fanmf shimnmf theinmf.",
            verb_read: "Naonmf lairiknmf panmf.",
            verb_neg_see: "Fanmf shimnmf manmf theinmf.",
        },
        WaveCase {
            code: "njh",
            cop_aff: "Okinjh ezhonjh.",
            cop_neg: "Okinjh monjh ezhonjh.",
            verb_see: "Furronjh okinjh hmunjh.",
            verb_read: "Ngaronjh kakonjh phrinjh.",
            verb_neg_see: "Furronjh okinjh monjh hmunjh.",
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
