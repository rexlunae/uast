//! Integration tests for Milestone 63 (530 built-in languages):
//! 1. Full 7-language ditransitives (`uast:give` & `uast:send`) including
//!    Japanese `あげる` / `送る` (`に` recipient `Iobj` + `を` theme `Obj`),
//!    unifying English double-object & `to`-dative, Russian dative, German
//!    dative, French `à`, Spanish `a`, Esperanto `al`, and Japanese `に`.
//! 2. Seven-language nature & botany/bird core (`lake`, `hill`, `field`,
//!    `seed`, `root`, `branch`, `wing`, `feather`).
//! 3. Wave 53 (+10 major living Austronesian & Mayan languages -> **530 built-in
//!    languages**): `mdh` (Maguindanaon), `mrw` (Maranao), `tsg` (Tausug),
//!    `gor` (Gorontalo), `nia` (Nias), `tzo` (Tzotzil), `tzh` (Tzeltal),
//!    `mam` (Mam), `kek` (Q'eqchi'), `cak` (Kaqchikel).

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
fn ditransitive_give_and_send_unify_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English ditransitive `give` analysis lowers across ALL 6 targets
    //    including Japanese `子供が友達に本をあげる。`!
    let en_give = SentenceAnalysis::read("The child gives the friend the book.", &en)
        .expect("reads en double-object give");
    assert_eq!(
        en_give.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が友達に本をあげる。"
    );
    assert_eq!(
        en_give.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок даёт другу книгу."
    );
    assert_eq!(
        en_give.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind gibt dem Freund das Buch."
    );
    assert_eq!(
        en_give.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant donne le livre à l'ami."
    );
    assert_eq!(
        en_give.realize(&en, &es, &[]).expect("en->es"),
        "El niño da el libro al amigo."
    );
    assert_eq!(
        en_give.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano donas la libron al la amiko."
    );

    // 2. Prepositional `give ... to ...` and ditransitive `send` also lower
    //    cleanly into Japanese `あげる`/`あげた`/`送る`/`送った`!
    assert_eq!(
        translate_one("en", "ja", "The child gave the book to the friend."),
        "子供が友達に本をあげた。"
    );
    assert_eq!(
        translate_one("fr", "ja", "L'enfant donne le livre à l'ami."),
        "子供が友達に本をあげる。"
    );
    assert_eq!(
        translate_one("en", "ja", "The child sends the friend the letter."),
        "子供が友達に手紙を送る。"
    );
    assert_eq!(
        translate_one("en", "ja", "The child sent the letter to the friend."),
        "子供が友達に手紙を送った。"
    );

    // 3. One Japanese ditransitive analysis (`子供が友達に本をあげる。`) lowers
    //    across ALL 6 other core languages!
    let ja_give =
        SentenceAnalysis::read("子供が友達に本をあげる。", &ja).expect("reads ja ditransitive");
    assert_eq!(
        ja_give.realize(&ja, &en, &[]).expect("ja->en"),
        "Child gives friend book."
    );
    assert_eq!(
        ja_give.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Ребёнок даёт другу книгу."
    );
    assert_eq!(
        ja_give.realize(&ja, &de, &[]).expect("ja->de"),
        "Kind gibt Freund Buch."
    );
    assert_eq!(
        ja_give.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Enfant donne livre à ami."
    );
    assert_eq!(
        ja_give.realize(&ja, &es, &[]).expect("ja->es"),
        "Niño da libro a amigo."
    );
    assert_eq!(
        ja_give.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Infano donas libron al amiko."
    );

    // 4. Japanese ditransitive `送る` (`子供が友達に手紙を送った。`) lowers cleanly.
    let ja_send = SentenceAnalysis::read("子供が友達に手紙を送った。", &ja)
        .expect("reads ja ditransitive send");
    assert_eq!(
        ja_send.realize(&ja, &en, &[]).expect("ja->en send"),
        "Child sent friend letter."
    );
    assert_eq!(
        ja_send.realize(&ja, &de, &[]).expect("ja->de send"),
        "Kind schickte Freund Brief."
    );
}

#[test]
fn nature_botany_and_bird_core_transfer_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The lake is cold."),
        "Озеро холодное."
    );
    assert_eq!(
        translate_one("en", "de", "The bird is on the branch."),
        "Der Vogel ist auf dem Ast."
    );
    assert_eq!(
        translate_one("en", "fr", "The house is on the hill."),
        "La maison est sur la colline."
    );
    assert_eq!(
        translate_one("en", "es", "The horse runs in the field."),
        "El caballo corre en el campo."
    );
    assert_eq!(
        translate_one("en", "eo", "The feather is white."),
        "La plumo estas blanka."
    );
    assert_eq!(
        translate_one(
            "en",
            "ja",
            "The bird is at the lake.".replace("at", "in").as_str()
        ),
        "鳥が湖にいる。"
    );
    assert_eq!(
        translate_one("en", "ru", "The tree has roots."),
        "У дерева есть корни."
    );
}

#[test]
fn wave53_ten_major_living_languages_reach_530_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 530,
        "expected at least 530 built-in languages after Wave 53, got {}",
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
            code: "mdh",
            cop_aff: "Walay masla.",
            cop_neg: "Walay dii masla.",
            verb_see: "Asum pedsuleng walay.",
            verb_read: "Wata pedbasa kitabm.",
            verb_neg_see: "Asum dii pedsuleng walay.",
        },
        WaveCase {
            code: "mrw",
            cop_aff: "Walai malaa.",
            cop_neg: "Walai daam malaa.",
            verb_see: "Asoo pkhailay walai.",
            verb_read: "Wataa pmbatiya kitabr.",
            verb_neg_see: "Asoo daam pkhailay walai.",
        },
        WaveCase {
            code: "tsg",
            cop_aff: "Baay dakul.",
            cop_neg: "Baay bukun dakul.",
            verb_see: "Idu kakita baay.",
            verb_read: "Bataa magbassa kitabt.",
            verb_neg_see: "Idu bukun kakita baay.",
        },
        WaveCase {
            code: "gor",
            cop_aff: "Bele daagor.",
            cop_neg: "Bele dila daagor.",
            verb_see: "Huo momilohe bele.",
            verb_read: "Walaag momaca bukug.",
            verb_neg_see: "Huo dila momilohe bele.",
        },
        WaveCase {
            code: "nia",
            cop_aff: "Omo sebua.",
            cop_neg: "Omo loenia sebua.",
            verb_see: "Asuu igiira omo.",
            verb_read: "Onoo mbaso bukuni.",
            verb_neg_see: "Asuu loenia igiira omo.",
        },
        WaveCase {
            code: "tzo",
            cop_aff: "Naatz mukul.",
            cop_neg: "Naatz muuk mukul.",
            verb_see: "Tzi xkil naatz.",
            verb_read: "Unin xchan vun.",
            verb_neg_see: "Tzi muuk xkil naatz.",
        },
        WaveCase {
            code: "tzh",
            cop_aff: "Naaht muk.",
            cop_neg: "Naaht maauk muk.",
            verb_see: "Tziht yil naaht.",
            verb_read: "Alal yaht jun.",
            verb_neg_see: "Tziht maauk yil naaht.",
        },
        WaveCase {
            code: "mam",
            cop_aff: "Jaa nimam.",
            cop_neg: "Jaa miin nimam.",
            verb_see: "Txyan ilon jaa.",
            verb_read: "Kwal skolin uuj.",
            verb_neg_see: "Txyan miin ilon jaa.",
        },
        WaveCase {
            code: "kek",
            cop_aff: "Ochoch nimla.",
            cop_neg: "Ochoch inkai nimla.",
            verb_see: "Tziq naxril ochoch.",
            verb_read: "Kokal naxrilhu huuq.",
            verb_neg_see: "Tziq inkai naxril ochoch.",
        },
        WaveCase {
            code: "cak",
            cop_aff: "Jay nimlaj.",
            cop_neg: "Jay manak nimlaj.",
            verb_see: "Tzik nutzet jay.",
            verb_read: "Akwal nusikij wujk.",
            verb_neg_see: "Tzik manak nutzet jay.",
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
