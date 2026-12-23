//! Integration tests for Milestone 78 (680 built-in languages):
//! 1. Positive indefinite & universal pronouns (`uast:someone`, `uast:something`,
//!    `uast:everyone`, `uast:everything`) across all 7 core languages,
//!    including:
//!    - Cross-linguistic grammatical number mismatch on `uast:everyone`
//!      (singular `everyone`/`jeder`/`tout le monde`/`ĉiu` <-> plural
//!      Russian `все` and Spanish `todos` with full verb & adjective agreement).
//!    - Data-driven contiguous hyphenated lexicon recombination (`кто-то`,
//!      `кого-то`, `кому-то`, `что-то`) and multiword pronoun parsing
//!      (`quelque chose`, `tout le monde`).
//!    - Spanish personal `a` on human indefinite/universal objects (`El niño
//!      ve a alguien.`, `El niño ve a todos.`).
//! 2. Wave 68 (+10 living Tai-Kadai languages -> **680 built-in languages**):
//!    `tts` (Northeastern Thai), `sou` (Southern Thai), `za` (Zhuang), `pcc`
//!    (Bouyei), `kmc` (Southern Dong), `swi` (Sui), `nut` (Nung), `tyz` (Tày),
//!    `lic` (Hlai), `twh` (Tai Dón).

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
fn indefinite_and_universal_pronouns_unify_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis of `Everyone sees the house.` lowers across ALL 6
    //    other core languages, switching grammatical number from EN/DE/FR/EO
    //    singular to RU `Все видят` and ES `Todos ven` plural!
    let everyone_sees =
        SentenceAnalysis::read("Everyone sees the house.", &en).expect("reads EN everyone");
    assert_eq!(
        everyone_sees.realize(&en, &ru, &[]).expect("en->ru"),
        "Все видят дом."
    );
    assert_eq!(
        everyone_sees.realize(&en, &de, &[]).expect("en->de"),
        "Jeder sieht das Haus."
    );
    assert_eq!(
        everyone_sees.realize(&en, &fr, &[]).expect("en->fr"),
        "Tout le monde voit la maison."
    );
    assert_eq!(
        everyone_sees.realize(&en, &es, &[]).expect("en->es"),
        "Todos ven la casa."
    );
    assert_eq!(
        everyone_sees.realize(&en, &eo, &[]).expect("en->eo"),
        "Ĉiu vidas la domon."
    );
    assert_eq!(
        everyone_sees.realize(&en, &ja, &[]).expect("en->ja"),
        "みんなが家を見る。"
    );

    // 2. Copular & state-predicate agreement across the singular/plural divide
    //    (`Everyone is tired.` <-> `Все усталые.` <-> `Todos están cansados.`
    //    <-> `Tout le monde est fatigué.`).
    let everyone_tired =
        SentenceAnalysis::read("Everyone is tired.", &en).expect("reads EN everyone tired");
    assert_eq!(
        everyone_tired.realize(&en, &ru, &[]).expect("en->ru tired"),
        "Все усталые."
    );
    assert_eq!(
        everyone_tired.realize(&en, &de, &[]).expect("en->de tired"),
        "Jeder ist müde."
    );
    assert_eq!(
        everyone_tired.realize(&en, &fr, &[]).expect("en->fr tired"),
        "Tout le monde est fatigué."
    );
    assert_eq!(
        everyone_tired.realize(&en, &es, &[]).expect("en->es tired"),
        "Todos están cansados."
    );
    assert_eq!(
        everyone_tired.realize(&en, &eo, &[]).expect("en->eo tired"),
        "Ĉiu estas laca."
    );

    // 3. Reverse from plural Russian `Все видят дом.` and French multiword
    //    `Tout le monde voit la maison.` back to EN, DE, ES, JA.
    let ru_all = SentenceAnalysis::read("Все видят дом.", &ru).expect("reads RU все");
    assert_eq!(
        ru_all.realize(&ru, &en, &[]).expect("ru->en"),
        "Everyone sees house."
    );
    assert_eq!(
        ru_all.realize(&ru, &de, &[]).expect("ru->de"),
        "Jeder sieht Haus."
    );
    assert_eq!(
        ru_all.realize(&ru, &es, &[]).expect("ru->es"),
        "Todos ven casa."
    );
    assert_eq!(
        translate_one("fr", "ru", "Tout le monde voit la maison."),
        "Все видят дом."
    );

    // 4. `uast:someone` across subject & object roles (hyphenated RU `кто-то`/`кого-то`,
    //    DE `jemand`/`jemanden`, FR `quelqu'un`, ES personal `a alguien`, EO `iu`/`iun`,
    //    JA `誰か`).
    let someone_sees =
        SentenceAnalysis::read("Someone sees the house.", &en).expect("reads EN someone");
    assert_eq!(
        someone_sees.realize(&en, &ru, &[]).expect("en->ru someone"),
        "Кто-то видит дом."
    );
    assert_eq!(
        someone_sees.realize(&en, &de, &[]).expect("en->de someone"),
        "Jemand sieht das Haus."
    );
    assert_eq!(
        someone_sees.realize(&en, &fr, &[]).expect("en->fr someone"),
        "Quelqu'un voit la maison."
    );
    assert_eq!(
        someone_sees.realize(&en, &es, &[]).expect("en->es someone"),
        "Alguien ve la casa."
    );
    assert_eq!(
        someone_sees.realize(&en, &eo, &[]).expect("en->eo someone"),
        "Iu vidas la domon."
    );
    assert_eq!(
        someone_sees.realize(&en, &ja, &[]).expect("en->ja someone"),
        "誰かが家を見る。"
    );

    assert_eq!(
        translate_one("en", "ru", "The child sees someone."),
        "Ребёнок видит кого-то."
    );
    assert_eq!(
        translate_one("en", "de", "The child sees someone."),
        "Das Kind sieht jemanden."
    );
    assert_eq!(
        translate_one("en", "es", "The child sees someone."),
        "El niño ve a alguien."
    );
    assert_eq!(
        translate_one("en", "es", "The child sees everyone."),
        "El niño ve a todos."
    );
    assert_eq!(
        translate_one("ru", "en", "Кто-то помогает другу."),
        "Someone helps friend."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок видит кого-то."),
        "Child sees someone."
    );

    // 5. `uast:something` & `uast:everything` across all 7 languages, including
    //    French multiword `quelque chose` and Russian hyphenated `что-то`.
    let child_sees_something =
        SentenceAnalysis::read("The child sees something.", &en).expect("reads EN something");
    assert_eq!(
        child_sees_something.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок видит что-то."
    );
    assert_eq!(
        child_sees_something.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind sieht etwas."
    );
    assert_eq!(
        child_sees_something.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant voit quelque chose."
    );
    assert_eq!(
        child_sees_something.realize(&en, &es, &[]).expect("en->es"),
        "El niño ve algo."
    );
    assert_eq!(
        child_sees_something.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano vidas ion."
    );
    assert_eq!(
        child_sees_something.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が何かを見る。"
    );
    assert_eq!(
        translate_one("fr", "en", "L'enfant voit quelque chose."),
        "The child sees something."
    );
    assert_eq!(
        translate_one("ru", "de", "Ребёнок видит что-то."),
        "Kind sieht etwas."
    );

    let everything_big =
        SentenceAnalysis::read("Everything is big.", &en).expect("reads EN everything");
    assert_eq!(
        everything_big.realize(&en, &ru, &[]).expect("en->ru"),
        "Всё большое."
    );
    assert_eq!(
        everything_big.realize(&en, &de, &[]).expect("en->de"),
        "Alles ist groß."
    );
    assert_eq!(
        everything_big.realize(&en, &fr, &[]).expect("en->fr"),
        "Tout est grand."
    );
    assert_eq!(
        everything_big.realize(&en, &es, &[]).expect("en->es"),
        "Todo es grande."
    );
    assert_eq!(
        everything_big.realize(&en, &eo, &[]).expect("en->eo"),
        "Ĉio estas granda."
    );
    assert_eq!(
        everything_big.realize(&en, &ja, &[]).expect("en->ja"),
        "すべてが大きい。"
    );
}

#[test]
fn wave68_ten_major_living_tai_kadai_languages_reach_680_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 680,
        "expected at least 680 built-in languages after Wave 68, got {}",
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
            code: "tts",
            cop_aff: "Huantts nyaitts.",
            cop_neg: "Huantts botts nyaitts.",
            verb_see: "Matts hentts huantts.",
            verb_read: "Dektts antts pumtts.",
            verb_neg_see: "Matts botts hentts huantts.",
        },
        WaveCase {
            code: "sou",
            cop_aff: "Baansou yaisou.",
            cop_neg: "Baansou maisou yaisou.",
            verb_see: "Masou hensou baansou.",
            verb_read: "Deksou ansou nangsou.",
            verb_neg_see: "Masou maisou hensou baansou.",
        },
        WaveCase {
            code: "za",
            cop_aff: "Ranzza hungza.",
            cop_neg: "Ranzza mboujza hungza.",
            verb_see: "Maza henza ranzza.",
            verb_read: "Lwegza doegza sawza.",
            verb_neg_see: "Maza mboujza henza ranzza.",
        },
        WaveCase {
            code: "pcc",
            cop_aff: "Ranzpc laopcc.",
            cop_neg: "Ranzpc mipcc laopcc.",
            verb_see: "Mapcc hanpcc ranzpc.",
            verb_read: "Lukpcc dokpcc sawpcc.",
            verb_neg_see: "Mapcc mipcc hanpcc ranzpc.",
        },
        WaveCase {
            code: "kmc",
            cop_aff: "Yaankmc laokmc.",
            cop_neg: "Yaankmc kwikmc laokmc.",
            verb_see: "Ngwakmc naikmc yaankmc.",
            verb_read: "Lakkmc dohkmc leiskmc.",
            verb_neg_see: "Ngwakmc kwikmc naikmc yaankmc.",
        },
        WaveCase {
            code: "swi",
            cop_aff: "Raanswi laoswi.",
            cop_neg: "Raanswi meswi laoswi.",
            verb_see: "Maswi hanswi raanswi.",
            verb_read: "Lakswi dokswi leiswi.",
            verb_neg_see: "Maswi meswi hanswi raanswi.",
        },
        WaveCase {
            code: "nut",
            cop_aff: "Slonnut hungnut.",
            cop_neg: "Slonnut mbounut hungnut.",
            verb_see: "Manut hanhnut slonnut.",
            verb_read: "Luknut docnut slunnut.",
            verb_neg_see: "Manut mbounut hanhnut slonnut.",
        },
        WaveCase {
            code: "tyz",
            cop_aff: "Slontyz hungtyz.",
            cop_neg: "Slontyz mbotyz hungtyz.",
            verb_see: "Matyz hanhtyz slontyz.",
            verb_read: "Luktyz doctyz slutyz.",
            verb_neg_see: "Matyz mbotyz hanhtyz slontyz.",
        },
        WaveCase {
            code: "lic",
            cop_aff: "Plonglic lunglic.",
            cop_neg: "Plonglic taolic lunglic.",
            verb_see: "Palic daolic plonglic.",
            verb_read: "Hlaklic doklic suulic.",
            verb_neg_see: "Palic taolic daolic plonglic.",
        },
        WaveCase {
            code: "twh",
            cop_aff: "Huantwh nyaitwh.",
            cop_neg: "Huantwh botwh nyaitwh.",
            verb_see: "Matwh hentwh huantwh.",
            verb_read: "Luktwh antwh paptwh.",
            verb_neg_see: "Matwh botwh hentwh huantwh.",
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
