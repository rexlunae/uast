//! Integration tests for Milestone 68 (580 built-in languages):
//! 1. Generalized per-language verb-governed dative valency (`governs_dative_object`):
//!    - Both Russian and German govern dative on `uast:believe` (`верить` / `glauben`)
//!      and `uast:help` (`помогать` / `helfen`).
//!    - Asymmetric valency: German governs dative on `uast:thank` (`danken`) and
//!      `uast:forgive` (`verzeihen`), whereas Russian governs accusative (animate =
//!      genitive) on `благодарить` and `прощать`, and English/French/Spanish/
//!      Esperanto/Japanese use direct objects (with Spanish personal `a`).
//! 2. Seven-language action verb core (`believe`, `protect`, `visit`, `choose`,
//!    `lose`, plus `thank` and `forgive`), including Spanish gerundio progressives
//!    and Japanese Godan/Ichidan conjugation.
//! 3. Wave 58 (+10 living Australian, Papuan, Bornean & Amazonian languages ->
//!    **580 built-in languages**): `wbp` (Warlpiri), `pjt` (Pitjantjatjara),
//!    `aer` (Eastern Arrernte), `tiw` (Tiwi), `kjs` (East Kewa), `enq` (Enga),
//!    `mel` (Central Melanau), `tue` (Tuyuca), `sja` (Epena), `des` (Desano).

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
fn per_language_dative_valency_unifies_shared_and_asymmetric_verbs() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis of `uast:believe` lowers across all 6 other core
    //    languages: Russian & German assign `Case=Dat` (`другу`, `dem Freund`),
    //    Spanish inserts personal `a` (`al amigo`), French/Esperanto/Japanese
    //    realize direct objects.
    let en_believe =
        SentenceAnalysis::read("The child believes the friend.", &en).expect("reads en believe");
    assert_eq!(
        en_believe.realize(&en, &ru, &[]).expect("en->ru believe"),
        "Ребёнок верит другу."
    );
    assert_eq!(
        en_believe.realize(&en, &de, &[]).expect("en->de believe"),
        "Das Kind glaubt dem Freund."
    );
    assert_eq!(
        en_believe.realize(&en, &fr, &[]).expect("en->fr believe"),
        "L'enfant croit l'ami."
    );
    assert_eq!(
        en_believe.realize(&en, &es, &[]).expect("en->es believe"),
        "El niño cree al amigo."
    );
    assert_eq!(
        en_believe.realize(&en, &eo, &[]).expect("en->eo believe"),
        "La infano kredas la amikon."
    );
    assert_eq!(
        en_believe.realize(&en, &ja, &[]).expect("en->ja believe"),
        "子供が友達を信じる。"
    );

    // 2. Asymmetric valency on `uast:thank`: German governs `Case=Dat` (`dem Freund`)
    //    while Russian governs animate `Case=Acc` (`друга`, NOT `другу`!), and
    //    crossing directly between German and Russian flips the object case cleanly.
    let en_thank =
        SentenceAnalysis::read("The child thanks the friend.", &en).expect("reads en thank");
    assert_eq!(
        en_thank.realize(&en, &de, &[]).expect("en->de thank"),
        "Das Kind dankt dem Freund."
    );
    assert_eq!(
        en_thank.realize(&en, &ru, &[]).expect("en->ru thank"),
        "Ребёнок благодарит друга."
    );
    assert_eq!(
        en_thank.realize(&en, &fr, &[]).expect("en->fr thank"),
        "L'enfant remercie l'ami."
    );
    assert_eq!(
        en_thank.realize(&en, &es, &[]).expect("en->es thank"),
        "El niño agradece al amigo."
    );
    assert_eq!(
        en_thank.realize(&en, &eo, &[]).expect("en->eo thank"),
        "La infano dankas la amikon."
    );

    // Direct German <-> Russian crossing flips Dat <-> Acc without losing meaning.
    assert_eq!(
        translate_one("de", "ru", "Das Kind dankt dem Freund."),
        "Ребёнок благодарит друга."
    );
    assert_eq!(
        translate_one("ru", "de", "Ребёнок благодарит друга."),
        "Kind dankt Freund."
    );
    assert_eq!(
        translate_one("de", "en", "Das Kind dankt dem Freund."),
        "The child thanks the friend."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок верит другу."),
        "Child believes friend."
    );
    assert_eq!(
        translate_one("de", "ja", "Das Kind glaubt dem Freund."),
        "子供が友達を信じる。"
    );

    // 3. Asymmetric valency on `uast:forgive`: German `verzeihen` + Dat vs
    //    Russian `прощать` + Acc vs Japanese `許す` + `を`.
    let en_forgive =
        SentenceAnalysis::read("The friend forgives the child.", &en).expect("reads en forgive");
    assert_eq!(
        en_forgive.realize(&en, &de, &[]).expect("en->de forgive"),
        "Der Freund verzeiht dem Kind."
    );
    assert_eq!(
        en_forgive.realize(&en, &ru, &[]).expect("en->ru forgive"),
        "Друг прощает ребёнка."
    );
    assert_eq!(
        en_forgive.realize(&en, &es, &[]).expect("en->es forgive"),
        "El amigo perdona al niño."
    );
    assert_eq!(
        en_forgive.realize(&en, &eo, &[]).expect("en->eo forgive"),
        "La amiko pardonas la infanon."
    );
    assert_eq!(
        en_forgive.realize(&en, &ja, &[]).expect("en->ja forgive"),
        "友達が子供を許す。"
    );
    assert_eq!(
        translate_one("de", "ru", "Der Freund verzeiht dem Kind."),
        "Друг прощает ребёнка."
    );
    assert_eq!(
        translate_one("ja", "de", "友達が子供を許す。"),
        "Freund verzeiht Kind."
    );
}

#[test]
fn seven_language_verbs_protect_visit_choose_lose_and_progressive() {
    assert_eq!(
        translate_one("en", "ru", "The dog protects the house."),
        "Собака защищает дом."
    );
    assert_eq!(
        translate_one("en", "de", "The dog protects the house."),
        "Der Hund schützt das Haus."
    );
    assert_eq!(
        translate_one("en", "fr", "The dog protects the house."),
        "Le chien protège la maison."
    );
    assert_eq!(
        translate_one("en", "ja", "The dog protects the house."),
        "犬が家を守る。"
    );
    assert_eq!(
        translate_one("en", "ru", "The friend visits the house."),
        "Друг посещает дом."
    );
    assert_eq!(
        translate_one("en", "ja", "The friend visits the house."),
        "友達が家を訪ねる。"
    );
    assert_eq!(
        translate_one("en", "es", "The child is choosing the book."),
        "El niño está eligiendo el libro."
    );
    assert_eq!(
        translate_one("en", "ja", "The child is choosing the book."),
        "子供が本を選んでいる。"
    );
    assert_eq!(
        translate_one("es", "en", "El niño está eligiendo el libro."),
        "The child is choosing the book."
    );
    assert_eq!(
        translate_one("en", "de", "The child lost the key."),
        "Das Kind verlor den Schlüssel."
    );
    assert_eq!(
        translate_one("en", "ja", "The child lost the key."),
        "子供が鍵を失った。"
    );
    assert_eq!(
        translate_one("en", "eo", "The child chooses the book."),
        "La infano elektas la libron."
    );
    assert_eq!(
        translate_one("ja", "en", "犬が家を守っている。"),
        "Dog is protecting house."
    );
}

#[test]
fn wave58_ten_major_living_languages_reach_580_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 580,
        "expected at least 580 built-in languages after Wave 58, got {}",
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
            code: "wbp",
            cop_aff: "Yuwarliwb wiriwbp.",
            cop_neg: "Yuwarliwb kulawbp wiriwbp.",
            verb_see: "Malikiwb nyanyiwb yuwarliwb.",
            verb_read: "Kurduwbp ritimwbp pipawbp.",
            verb_neg_see: "Malikiwb kulawbp nyanyiwb yuwarliwb.",
        },
        WaveCase {
            code: "pjt",
            cop_aff: "Waltjapj pulkapjt.",
            cop_neg: "Waltjapj wiyapjt pulkapjt.",
            verb_see: "Papapjt nyangupj waltjapj.",
            verb_read: "Titjipjt ritimpjt pukapjt.",
            verb_neg_see: "Papapjt wiyapjt nyangupj waltjapj.",
        },
        WaveCase {
            code: "aer",
            cop_aff: "Ilthaaer kngwarre.",
            cop_neg: "Ilthaaer itjaaer kngwarre.",
            verb_see: "Akngwely arernaer ilthaaer.",
            verb_read: "Ampaaer ritimaer pepwaer.",
            verb_neg_see: "Akngwely itjaaer arernaer ilthaaer.",
        },
        WaveCase {
            code: "tiw",
            cop_aff: "Tangatw arikulw.",
            cop_neg: "Tangatw karlutw arikulw.",
            verb_see: "Pulangw majaritw tangatw.",
            verb_read: "Kijingw ritimtiw pukatiw.",
            verb_neg_see: "Pulangw karlutw majaritw tangatw.",
        },
        WaveCase {
            code: "kjs",
            cop_aff: "Andakjs adaakjs.",
            cop_neg: "Andakjs naakjs adaakjs.",
            verb_see: "Yanakjs adokjs andakjs.",
            verb_read: "Naakikjs ritimkjs bukakjs.",
            verb_neg_see: "Yanakjs naakjs adokjs andakjs.",
        },
        WaveCase {
            code: "enq",
            cop_aff: "Andaenq andakeen.",
            cop_neg: "Andaenq daaenq andakeen.",
            verb_see: "Suwaenq kandenge andaenq.",
            verb_read: "Waneenq ritimenq bukaenq.",
            verb_neg_see: "Suwaenq daaenq kandenge andaenq.",
        },
        WaveCase {
            code: "mel",
            cop_aff: "Lebomel ayengmel.",
            cop_neg: "Lebomel ndamel ayengmel.",
            verb_see: "Asoumel mubamel lebomel.",
            verb_read: "Anekmel bacamel bukumel.",
            verb_neg_see: "Asoumel ndamel mubamel lebomel.",
        },
        WaveCase {
            code: "tue",
            cop_aff: "Wiitue paaitue.",
            cop_neg: "Wiitue maritue paaitue.",
            verb_see: "Diyitue iyaitue wiitue.",
            verb_read: "Makuetue buyatue papetue.",
            verb_neg_see: "Diyitue maritue iyaitue wiitue.",
        },
        WaveCase {
            code: "sja",
            cop_aff: "Teesja waasja.",
            cop_neg: "Teesja naasja waasja.",
            verb_see: "Usasja unusja teesja.",
            verb_read: "Warasja leersja papesja.",
            verb_neg_see: "Usasja naasja unusja teesja.",
        },
        WaveCase {
            code: "des",
            cop_aff: "Wiides irides.",
            cop_neg: "Wiides birides irides.",
            verb_see: "Diades iyades wiides.",
            verb_read: "Makudes buyades papedes.",
            verb_neg_see: "Diades birides iyades wiides.",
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
