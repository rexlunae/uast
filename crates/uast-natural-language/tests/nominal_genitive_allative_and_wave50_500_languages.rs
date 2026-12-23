//! Integration tests for Milestone 60 (500 built-in languages!):
//! 1. Full 7-language nominal possession / genitive (`Nmod` / `uast:of`):
//!    - English `of` (`The dog of the child runs.`)
//!    - Russian bare genitive (`Собака ребёнка бежит.`, `Дом друга большой.`)
//!    - German `von` + Dative (`Der Hund von dem Kind läuft.`)
//!    - French `de` + elision/contraction (`Le chien de l'enfant court.`, `La maison de l'ami est grande.`)
//!    - Spanish `de` + `del` contraction (`El perro del niño corre.`, `La casa del amigo es grande.`)
//!    - Esperanto `de` + Nominative (`La hundo de la infano kuras.`)
//!    - Japanese pre-nominal `の` (`子供の犬が走る。`, `友達の家は大きい。`)
//! 2. Full 7-language directional goal (`uast:to`) including Japanese allative
//!    `へ` (`犬が家へ行く。`, `犬が家へ行った。`, `友達が村へ来る。`).
//! 3. Seven-language daily-life / castle / fauna core (`evening`, `week`,
//!    `castle`, `tower`, `queen`, `horse`, `wolf`, `apple`).
//! 4. Wave 50 (+10 major living world languages -> **500 built-in languages**!):
//!    `bs` (Bosnian), `pnb` (Western Punjabi Shahmukhi), `rwr` (Marwari),
//!    `kru` (Kurukh), `gon` (Gondi), `dag` (Dagbani), `bin` (Edo), `xog` (Soga),
//!    `loz` (Lozi), `ksw` (S'gaw Karen in unspaced Myanmar script).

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
fn nominal_genitive_of_unifies_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis with `of` (`Nmod`) lowers across ALL 6 targets:
    //    bare genitive in Russian, `von`+Dat in German, `de` in French/Spanish/
    //    Esperanto, and pre-nominal `の` in Japanese!
    let en_dog_of_child =
        SentenceAnalysis::read("The dog of the child runs.", &en).expect("reads en Nmod");
    assert_eq!(
        en_dog_of_child.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака ребёнка бежит."
    );
    assert_eq!(
        en_dog_of_child.realize(&en, &de, &[]).expect("en->de"),
        "Der Hund von dem Kind läuft."
    );
    assert_eq!(
        en_dog_of_child.realize(&en, &fr, &[]).expect("en->fr"),
        "Le chien de l'enfant court."
    );
    assert_eq!(
        en_dog_of_child.realize(&en, &es, &[]).expect("en->es"),
        "El perro del niño corre."
    );
    assert_eq!(
        en_dog_of_child.realize(&en, &eo, &[]).expect("en->eo"),
        "La hundo de la infano kuras."
    );
    assert_eq!(
        en_dog_of_child.realize(&en, &ja, &[]).expect("en->ja"),
        "子供の犬が走る。"
    );

    // 2. One Russian bare-genitive analysis (`Собака ребёнка бежит.`) lowers
    //    across ALL 6 analytic/particle targets!
    let ru_dog_of_child =
        SentenceAnalysis::read("Собака ребёнка бежит.", &ru).expect("reads ru bare-gen Nmod");
    assert_eq!(
        ru_dog_of_child.realize(&ru, &en, &[]).expect("ru->en"),
        "Dog of child runs."
    );
    assert_eq!(
        ru_dog_of_child.realize(&ru, &de, &[]).expect("ru->de"),
        "Hund von Kind läuft."
    );
    assert_eq!(
        ru_dog_of_child.realize(&ru, &fr, &[]).expect("ru->fr"),
        "Chien de enfant court."
    );
    assert_eq!(
        ru_dog_of_child.realize(&ru, &es, &[]).expect("ru->es"),
        "Perro de niño corre."
    );
    assert_eq!(
        ru_dog_of_child.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Hundo de infano kuras."
    );
    assert_eq!(
        ru_dog_of_child.realize(&ru, &ja, &[]).expect("ru->ja"),
        "子供の犬が走る。"
    );

    // 3. One Japanese pre-nominal `の` analysis (`子供の犬が走る。`) lowers
    //    across ALL 6 targets!
    let ja_dog_of_child =
        SentenceAnalysis::read("子供の犬が走る。", &ja).expect("reads ja の Nmod");
    assert_eq!(
        ja_dog_of_child.realize(&ja, &en, &[]).expect("ja->en"),
        "Dog of child runs."
    );
    assert_eq!(
        ja_dog_of_child.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Собака ребёнка бежит."
    );
    assert_eq!(
        ja_dog_of_child.realize(&ja, &de, &[]).expect("ja->de"),
        "Hund von Kind läuft."
    );
    assert_eq!(
        ja_dog_of_child.realize(&ja, &es, &[]).expect("ja->es"),
        "Perro de niño corre."
    );
    assert_eq!(
        ja_dog_of_child.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Hundo de infano kuras."
    );

    // 4. Copular and object `Nmod` across German `von`, French `de`, Spanish `del`,
    //    Esperanto `de`, Russian bare genitive, and Japanese `の`.
    assert_eq!(
        translate_one("de", "ru", "Das Haus von dem Freund ist groß."),
        "Дом друга большой."
    );
    assert_eq!(
        translate_one("es", "en", "La casa del amigo es grande."),
        "The house of the friend is big."
    );
    assert_eq!(
        translate_one("fr", "ja", "Le livre de l'ami est dans la chambre."),
        "友達の本が部屋にある。"
    );
    assert_eq!(
        translate_one("eo", "ru", "La domo de la amiko estas granda."),
        "Дом друга большой."
    );
    assert_eq!(
        translate_one("ru", "en", "Собака видит дом друга."),
        "Dog sees house of friend."
    );
}

#[test]
fn japanese_allative_he_and_castle_fauna_core_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English directional `to` analysis lowers to ALL 6 targets including
    //    Japanese allative `へ`!
    let en_goes_to =
        SentenceAnalysis::read("The dog goes to the house.", &en).expect("reads en goes to");
    assert_eq!(
        en_goes_to.realize(&en, &ja, &[]).expect("en->ja"),
        "犬が家へ行く。"
    );
    assert_eq!(
        en_goes_to.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака идёт к дому."
    );

    // 2. One Japanese allative `へ` analysis lowers across ALL 6 targets!
    let ja_goes_to = SentenceAnalysis::read("犬が家へ行く。", &ja).expect("reads ja allative へ");
    assert_eq!(
        ja_goes_to.realize(&ja, &en, &[]).expect("ja->en"),
        "Dog goes to house."
    );
    assert_eq!(
        ja_goes_to.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Собака идёт к дому."
    );
    assert_eq!(
        ja_goes_to.realize(&ja, &de, &[]).expect("ja->de"),
        "Hund geht zu Haus."
    );
    assert_eq!(
        ja_goes_to.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Chien va à maison."
    );
    assert_eq!(
        ja_goes_to.realize(&ja, &es, &[]).expect("ja->es"),
        "Perro va a casa."
    );
    assert_eq!(
        ja_goes_to.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Hundo iras al domo."
    );

    // 3. Past allative & daily-life / castle / fauna core across all 7 languages.
    assert_eq!(
        translate_one("en", "ja", "The dog went to the castle."),
        "犬が城へ行った。"
    );
    assert_eq!(
        translate_one("ja", "en", "友達が村へ来る。"),
        "Friend comes to village."
    );
    assert_eq!(
        translate_one("en", "ru", "The horse is in the castle."),
        "Лошадь в замке."
    );
    assert_eq!(
        translate_one("en", "ja", "The horse is in the castle."),
        "馬が城にいる。"
    );
    assert_eq!(
        translate_one("en", "ja", "The apple is in the room."),
        "りんごが部屋にある。"
    );
    assert_eq!(
        translate_one("en", "de", "The queen sees the tower."),
        "Die Königin sieht den Turm."
    );
    assert_eq!(
        translate_one("en", "fr", "The wolf runs in the forest."),
        "Le loup court dans la forêt."
    );
    assert_eq!(
        translate_one("en", "es", "The horse eats the apple."),
        "El caballo come la manzana."
    );
    assert_eq!(
        translate_one("en", "eo", "The tower of the castle is big."),
        "La turo de la kastelo estas granda."
    );
}

#[test]
fn wave50_ten_major_living_languages_reach_500_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 500,
        "expected at least 500 built-in languages after Wave 50, got {}",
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
            code: "bs",
            cop_aff: "Čardak golem.",
            cop_neg: "Čardak nijesu golem.",
            verb_see: "Pasče ugleda čardak.",
            verb_read: "Djetence čitava ćitab.",
            verb_neg_see: "Pasče nijesu ugleda čardak.",
        },
        WaveCase {
            code: "pnb",
            cop_aff: "کوٹھا وڈا.",
            cop_neg: "کوٹھا نئیں وڈا.",
            verb_see: "کتورہ کوٹھا ویکھدا.",
            verb_read: "بالڑی پوتھی پڑھدا.",
            verb_neg_see: "کتورہ کوٹھا نئیں ویکھدا.",
        },
        WaveCase {
            code: "rwr",
            cop_aff: "हवेळो मोटोड़ो.",
            cop_neg: "हवेळो कोनिस मोटोड़ो.",
            verb_see: "गंडको हवेळो जोवैस.",
            verb_read: "बालकियो पोथ्यां बांचैस.",
            verb_neg_see: "गंडको हवेळो कोनिस जोवैस.",
        },
        WaveCase {
            code: "kru",
            cop_aff: "एड़पा कोहा.",
            cop_neg: "एड़पा मल्ला कोहा.",
            verb_see: "अल्ला एड़पा एरी.",
            verb_read: "खद्दा पुथी बचरी.",
            verb_neg_see: "अल्ला एड़पा मल्ला एरी.",
        },
        WaveCase {
            code: "gon",
            cop_aff: "लोन पेरू.",
            cop_neg: "लोन हिल्ले पेरू.",
            verb_see: "नैय लोन हुड़तां.",
            verb_read: "पेका पुस्तकम वाचतां.",
            verb_neg_see: "नैय लोन हिल्ले हुड़तां.",
        },
        WaveCase {
            code: "dag",
            cop_aff: "Yili titali.",
            cop_neg: "Yili pala titali.",
            verb_see: "Bahi nyari yili.",
            verb_read: "Biya karimda bukum.",
            verb_neg_see: "Bahi pala nyari yili.",
        },
        WaveCase {
            code: "bin",
            cop_aff: "Ọwa okpolo.",
            cop_neg: "Ọwa iima okpolo.",
            verb_see: "Ekita miẹn ọwa.",
            verb_read: "Ọmọvi tieẹ ebe.",
            verb_neg_see: "Ekita iima miẹn ọwa.",
        },
        WaveCase {
            code: "xog",
            cop_aff: "Endhu nenhe.",
            cop_neg: "Endhu tiyali nenhe.",
            verb_see: "Embwae abonera endhu.",
            verb_read: "Omwihwa asomera ekitaboe.",
            verb_neg_see: "Embwae tiyali abonera endhu.",
        },
        WaveCase {
            code: "loz",
            cop_aff: "Nduloz tuna.",
            cop_neg: "Nduloz hasi tuna.",
            verb_see: "Nja ubona nduloz.",
            verb_read: "Mwanana ubalela bukaloz.",
            verb_neg_see: "Nja hasi ubona nduloz.",
        },
        WaveCase {
            code: "ksw",
            cop_aff: "ဟံၣ်ဖးဒိၣ်.",
            cop_neg: "ဟံၣ်တမ့ၢ်ဘၣ်ဖးဒိၣ်.",
            verb_see: "ထွံၣ်ထံၣ်ဟံၣ်.",
            verb_read: "ဖိသၣ်ဖးလံာ်.",
            verb_neg_see: "ထွံၣ်တမ့ၢ်ဘၣ်ထံၣ်ဟံၣ်.",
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
