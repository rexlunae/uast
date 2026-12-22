//! Integration tests for Milestone 55:
//! 1. Seven-language arts, emotion & body core (`uast:sing`, `uast:laugh` [JA],
//!    `uast:cry`, `uast:song`, `uast:story`, `uast:hand`, `uast:eye`,
//!    `uast:heart`), including Russian irregular plurals `глаз`->`глаза` and
//!    `сердце`->`сердца` + short passive `Песня спета ребёнком.`, German
//!    strong verb `singen`/`sang`/`gesungen` and umlaut `Hände`, French
//!    `l'histoire`, `l'œil`->`les yeux`, Spanish feminine `-o` `la mano`,
//!    and Japanese `歌う`/`笑う`/`泣く`/`歌`/`物語`/`手`/`目`/`心`.
//! 2. Wave 45 (+10 major living world languages -> **450 built-in languages**
//!    representing 80M+ speakers across Europe, Asia, Africa & Oceania):
//!    `lb` (Luxembourgish), `nn` (Norwegian Nynorsk), `tpi` (Tok Pisin),
//!    `ckb` (Central Kurdish / Sorani), `awa` (Awadhi), `hne` (Chhattisgarhi),
//!    `bgc` (Haryanvi), `shn` (Shan), `mnw` (Mon), `aa` (Afar).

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
fn arts_emotion_and_body_core_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis (`sing` + `song`) lowers cleanly across ALL 6 targets.
    let sing = SentenceAnalysis::read("The child sings the song.", &en).expect("reads en sing");
    assert_eq!(
        sing.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок поёт песню."
    );
    assert_eq!(
        sing.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind singt das Lied."
    );
    assert_eq!(
        sing.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant chante la chanson."
    );
    assert_eq!(
        sing.realize(&en, &es, &[]).expect("en->es"),
        "El niño canta la canción."
    );
    assert_eq!(
        sing.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano kantas la kanton."
    );
    assert_eq!(
        sing.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が歌を歌う。"
    );

    // 2. Irregular body/art morphology across all 7 core languages.
    assert_eq!(
        translate_one("en", "ru", "The eyes are bright."),
        "Глаза светлые."
    );
    assert_eq!(
        translate_one("en", "fr", "The eyes are bright."),
        "Les yeux sont clairs."
    );
    assert_eq!(
        translate_one("en", "fr", "The story is long."),
        "L'histoire est longue."
    );
    assert_eq!(
        translate_one("fr", "en", "L'histoire est longue."),
        "The story is long."
    );
    assert_eq!(
        translate_one("en", "es", "The hand is warm."),
        "La mano es cálida."
    );
    assert_eq!(
        translate_one("en", "de", "The hands are cold."),
        "Die Hände sind kalt."
    );
    assert_eq!(
        translate_one("en", "de", "The child sang."),
        "Das Kind sang."
    );
    assert_eq!(
        translate_one("en", "ru", "The heart is strong."),
        "Сердце сильное."
    );
    assert_eq!(
        translate_one("ru", "en", "Песня спета ребёнком."),
        "Song is sung by child."
    );
    assert_eq!(
        translate_one("ru", "eo", "Песня спета ребёнком."),
        "Kanto estas kantita de infano."
    );
    assert_eq!(
        translate_one("en", "ja", "The child laughs."),
        "子供が笑う。"
    );
    assert_eq!(translate_one("ja", "en", "子供は泣いた。"), "Child cried.");
    assert_eq!(translate_one("ja", "en", "物語は長い。"), "Story is long.");
    assert_eq!(translate_one("ja", "en", "心は強い。"), "Heart is strong.");
    assert_eq!(translate_one("ja", "en", "手は暖かい。"), "Hand is warm.");
    assert_eq!(translate_one("ja", "en", "目は明るい。"), "Eye is bright.");
}

#[test]
fn wave45_ten_major_living_languages_reach_450_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 450,
        "expected at least 450 built-in languages after Wave 45, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let store = PackStore::with_builtins();

    // Preserve German `"Haus"` detection baseline alongside Luxembourgish (`lb`) & Tok Pisin (`tpi`).
    assert_eq!(store.detect_language("Haus"), Some(tag("de")));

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
            code: "lb",
            cop_aff: "Heem grouss.",
            cop_neg: "Heem net grouss.",
            verb_see: "Hond gesäit heem.",
            verb_read: "Kand liest liesbuch.",
            verb_neg_see: "Hond net gesäit heem.",
        },
        WaveCase {
            code: "nn",
            cop_aff: "Heim svær.",
            cop_neg: "Heim ikkje svær.",
            verb_see: "Bikkje ser heim.",
            verb_read: "Born les bok.",
            verb_neg_see: "Bikkje ikkje ser heim.",
        },
        WaveCase {
            code: "tpi",
            cop_aff: "Ples bikpela.",
            cop_neg: "Ples no bikpela.",
            verb_see: "Dok lukim ples.",
            verb_read: "Pikinini ridim buk.",
            verb_neg_see: "Dok no lukim ples.",
        },
        WaveCase {
            code: "ckb",
            cop_aff: "ماڵ گەورە.",
            cop_neg: "ماڵ نا گەورە.",
            verb_see: "سەگ ماڵ دەبینێت.",
            verb_read: "منداڵ پەرتووک دەخوێنێتەوە.",
            verb_neg_see: "سەگ ماڵ نا دەبینێت.",
        },
        WaveCase {
            code: "awa",
            cop_aff: "घरवा बड़का.",
            cop_neg: "घरवा नाहीं बड़का.",
            verb_see: "कुकुरवा घरवा देखत.",
            verb_read: "लरिकवा पोथिया पढ़त.",
            verb_neg_see: "कुकुरवा घरवा नाहीं देखत.",
        },
        WaveCase {
            code: "hne",
            cop_aff: "कुरिया बड़हर.",
            cop_neg: "कुरिया नइ बड़हर.",
            verb_see: "कुकरा कुरिया देखथे.",
            verb_read: "लइका पोथी पढ़थे.",
            verb_neg_see: "कुकरा कुरिया नइ देखथे.",
        },
        WaveCase {
            code: "bgc",
            cop_aff: "घेर घणा.",
            cop_neg: "घेर कोनी घणा.",
            verb_see: "कुत्तड़ा घेर देखै.",
            verb_read: "छोरा किताबड़ी पढ़ै.",
            verb_neg_see: "कुत्तड़ा घेर कोनी देखै.",
        },
        WaveCase {
            code: "shn",
            cop_aff: "ႁိူၼ်းယႂ်ႇ.",
            cop_neg: "ႁိူၼ်းဢမ်ႇယႂ်ႇ.",
            verb_see: "မႃႁၼ်ႁိူၼ်း.",
            verb_read: "လုၵ်ႈဢွၼ်ႇလူပပ်ႉ.",
            verb_neg_see: "မႃဢမ်ႇႁၼ်ႁိူၼ်း.",
        },
        WaveCase {
            code: "mnw",
            cop_aff: "သ္ၚိဇၞော်.",
            cop_neg: "သ္ၚိဟွံဇၞော်.",
            verb_see: "ကၠဵုညာတ်သ္ၚိ.",
            verb_read: "ကောန်ၚာ်ဗှ်လိက်.",
            verb_neg_see: "ကၠဵုဟွံညာတ်သ္ၚိ.",
        },
        WaveCase {
            code: "aa",
            cop_aff: "Buxa naba.",
            cop_neg: "Buxa ma naba.",
            verb_see: "Kuta buxa yable.",
            verb_read: "Awka kitaba yakriye.",
            verb_neg_see: "Kuta buxa ma yable.",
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
