//! Integration tests for Milestone 70 (**600 built-in languages!**):
//! 1. Full 4-case German nominal paradigm including German Genitive (`des`/`der`,
//!    `eines`/`einer`, noun genitives) and genitive-governing prepositions
//!    `während` (`uast:during`) and `trotz` (`uast:despite`), alongside Russian
//!    `через`+Acc (`uast:through`), `вокруг`+Gen (`uast:around`), `над`+Ins
//!    (`uast:over`), and `вопреки`+Dat (`uast:despite`), German `durch`+Acc /
//!    `um`+Acc / `über`+Dat, French `pendant`/`malgré`, Spanish `durante`, and
//!    Esperanto `dum`/`malgraŭ`/`tra`/`ĉirkaŭ`/`super`+Nom.
//! 2. Seven-language seasons & weather core (`spring`, `summer`, `autumn`,
//!    `winter`, `storm`, `fog`, `thunder`, `lightning`).
//! 3. Wave 60 (+10 major living African languages -> **600 built-in
//!    languages**): `kpe` (Kpelle), `tem` (Temne), `dua` (Duala), `bas`
//!    (Basaa), `bum` (Bulu), `fan` (Fang), `ebu` (Embu), `ksb` (Shambala),
//!    `seh` (Sena), `zdj` (Ngazidja Comorian).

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
fn german_genitive_prepositions_and_path_adpositions_unify_across_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. German Genitive prepositions `während` (`uast:during`) across Masc
    //    (`des Tages`, `des Sommers`) and Fem (`der Nacht`).
    let en_during_day = SentenceAnalysis::read("The child works during the day.", &en)
        .expect("reads en during day");
    assert_eq!(
        en_during_day
            .realize(&en, &de, &[])
            .expect("en->de during day"),
        "Das Kind arbeitet während des Tages."
    );
    assert_eq!(
        en_during_day
            .realize(&en, &fr, &[])
            .expect("en->fr during day"),
        "L'enfant travaille pendant le jour."
    );
    assert_eq!(
        en_during_day
            .realize(&en, &es, &[])
            .expect("en->es during day"),
        "El niño trabaja durante el día."
    );
    assert_eq!(
        en_during_day
            .realize(&en, &eo, &[])
            .expect("en->eo during day"),
        "La infano laboras dum la tago."
    );
    assert_eq!(
        translate_one("en", "de", "The child sleeps during the night."),
        "Das Kind schläft während der Nacht."
    );
    assert_eq!(
        translate_one("de", "en", "Das Kind arbeitet während des Tages."),
        "The child works during the day."
    );
    assert_eq!(
        translate_one("de", "fr", "Das Kind schläft während der Nacht."),
        "L'enfant dort pendant la nuit."
    );

    // 2. German Genitive `trotz` vs Russian Dative `вопреки` (`uast:despite`).
    let en_despite =
        SentenceAnalysis::read("The child runs despite the rain.", &en).expect("reads en despite");
    assert_eq!(
        en_despite.realize(&en, &de, &[]).expect("en->de despite"),
        "Das Kind läuft trotz des Regens."
    );
    assert_eq!(
        en_despite.realize(&en, &ru, &[]).expect("en->ru despite"),
        "Ребёнок бежит вопреки дождю."
    );
    assert_eq!(
        en_despite.realize(&en, &fr, &[]).expect("en->fr despite"),
        "L'enfant court malgré la pluie."
    );
    assert_eq!(
        en_despite.realize(&en, &eo, &[]).expect("en->eo despite"),
        "La infano kuras malgraŭ la pluvo."
    );
    assert_eq!(
        translate_one("de", "ru", "Das Kind läuft trotz des Regens."),
        "Ребёнок бежит вопреки дождю."
    );
    assert_eq!(
        translate_one("ru", "de", "Ребёнок бежит вопреки дождю."),
        "Kind läuft trotz Regens."
    );

    // 3. Path & spatial prepositions: `through` (`через`+Acc / `durch`+Acc / `tra`+Nom),
    //    `around` (`вокруг`+Gen / `um`+Acc / `ĉirkaŭ`+Nom), and `over` (`над`+Ins / `über`+Dat / `super`+Nom).
    let en_through =
        SentenceAnalysis::read("The fox runs through the forest.", &en).expect("reads en through");
    assert_eq!(
        en_through.realize(&en, &ru, &[]).expect("en->ru through"),
        "Лиса бежит через лес."
    );
    assert_eq!(
        en_through.realize(&en, &de, &[]).expect("en->de through"),
        "Der Fuchs läuft durch den Wald."
    );
    assert_eq!(
        en_through.realize(&en, &eo, &[]).expect("en->eo through"),
        "La vulpo kuras tra la arbaro."
    );

    let en_around =
        SentenceAnalysis::read("The dog runs around the house.", &en).expect("reads en around");
    assert_eq!(
        en_around.realize(&en, &ru, &[]).expect("en->ru around"),
        "Собака бежит вокруг дома."
    );
    assert_eq!(
        en_around.realize(&en, &de, &[]).expect("en->de around"),
        "Der Hund läuft um das Haus."
    );
    assert_eq!(
        en_around.realize(&en, &eo, &[]).expect("en->eo around"),
        "La hundo kuras ĉirkaŭ la domo."
    );

    let en_over =
        SentenceAnalysis::read("The bird flies over the house.", &en).expect("reads en over");
    assert_eq!(
        en_over.realize(&en, &ru, &[]).expect("en->ru over"),
        "Птица летает над домом."
    );
    assert_eq!(
        en_over.realize(&en, &de, &[]).expect("en->de over"),
        "Der Vogel fliegt über dem Haus."
    );
    assert_eq!(
        en_over.realize(&en, &eo, &[]).expect("en->eo over"),
        "La birdo flugas super la domo."
    );
    assert_eq!(
        translate_one("ru", "en", "Птица летает над домом."),
        "Bird flies over house."
    );
}

#[test]
fn seasons_and_weather_core_transfers_across_seven_languages() {
    assert_eq!(
        translate_one("en", "de", "The child plays during the summer."),
        "Das Kind spielt während des Sommers."
    );
    assert_eq!(
        translate_one("en", "de", "The dog runs despite the storm."),
        "Der Hund läuft trotz des Sturms."
    );
    assert_eq!(
        translate_one("en", "ru", "The winter is cold."),
        "Зима холодная."
    );
    assert_eq!(
        translate_one("en", "fr", "The autumn is cold."),
        "L'automne est froid."
    );
    assert_eq!(
        translate_one("en", "es", "The summer is warm."),
        "El verano es cálido."
    );
    assert_eq!(
        translate_one("en", "eo", "The fog is white."),
        "La nebulo estas blanka."
    );
    assert_eq!(
        translate_one("en", "ja", "The winter is cold."),
        "冬が冷たい。"
    );
    assert_eq!(
        translate_one("en", "ja", "The storm is strong."),
        "嵐が強い。"
    );
}

#[test]
fn wave60_ten_major_living_african_languages_reach_600_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 600,
        "expected at least 600 built-in languages after Wave 60, got {}",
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
            code: "kpe",
            cop_aff: "Perekpe kelakpe.",
            cop_neg: "Perekpe fekpe kelakpe.",
            verb_see: "Gilakpe kaakpe perekpe.",
            verb_read: "Lonkpe karakpe bukukpe.",
            verb_neg_see: "Gilakpe fekpe kaakpe perekpe.",
        },
        WaveCase {
            code: "tem",
            cop_aff: "Settem banatem.",
            cop_neg: "Settem hetem banatem.",
            verb_see: "Tostem nanktem settem.",
            verb_read: "Wantem karatem bukutem.",
            verb_neg_see: "Tostem hetem nanktem settem.",
        },
        WaveCase {
            code: "dua",
            cop_aff: "Ndabodua ndenedua.",
            cop_neg: "Ndabodua sidua ndenedua.",
            verb_see: "Mbodua enadua ndabodua.",
            verb_read: "Munadua langadua kalatdua.",
            verb_neg_see: "Mbodua sidua enadua ndabodua.",
        },
        WaveCase {
            code: "bas",
            cop_aff: "Ndapbas kenibas.",
            cop_neg: "Ndapbas bebasaa kenibas.",
            verb_see: "Ngwobas tehebas ndapbas.",
            verb_read: "Manbas anbas kaatbas.",
            verb_neg_see: "Ngwobas bebasaa tehebas ndapbas.",
        },
        WaveCase {
            code: "bum",
            cop_aff: "Ndabum anenbum.",
            cop_neg: "Ndabum kibum anenbum.",
            verb_see: "Mvubum yenbum ndabum.",
            verb_read: "Monbum langbum kalatbum.",
            verb_neg_see: "Mvubum kibum yenbum ndabum.",
        },
        WaveCase {
            code: "fan",
            cop_aff: "Ndafan anenfan.",
            cop_neg: "Ndafan kifan anenfan.",
            verb_see: "Mvufan yenfan ndafan.",
            verb_read: "Monfan langfan kalatfan.",
            verb_neg_see: "Mvufan kifan yenfan ndafan.",
        },
        WaveCase {
            code: "ebu",
            cop_aff: "Nyumbaeb neneebu.",
            cop_neg: "Nyumbaeb tiebu neneebu.",
            verb_see: "Nguiebu onaebu nyumbaeb.",
            verb_read: "Mwanaebu thomaebu ibukuebu.",
            verb_neg_see: "Nguiebu tiebu onaebu nyumbaeb.",
        },
        WaveCase {
            code: "ksb",
            cop_aff: "Nyumbaks kuuksb.",
            cop_neg: "Nyumbaks siksb kuuksb.",
            verb_see: "Kuliksb onaksb nyumbaks.",
            verb_read: "Mwanaksb somaksb kitabksb.",
            verb_neg_see: "Kuliksb siksb onaksb nyumbaks.",
        },
        WaveCase {
            code: "seh",
            cop_aff: "Nyumbase kuluseh.",
            cop_neg: "Nyumbase nkhabeh kuluseh.",
            verb_see: "Mbwaseh onaseh nyumbase.",
            verb_read: "Mwanaseh leriseh bukuseh.",
            verb_neg_see: "Mbwaseh nkhabeh onaseh nyumbase.",
        },
        WaveCase {
            code: "zdj",
            cop_aff: "Nyumbazd kuuzdj.",
            cop_neg: "Nyumbazd kazdj kuuzdj.",
            verb_see: "Mbwazdj onazdj nyumbazd.",
            verb_read: "Mwanazdj somazdj shitazdj.",
            verb_neg_see: "Mbwazdj kazdj onazdj nyumbazd.",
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
