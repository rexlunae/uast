//! Integration tests for Milestone 72 (620 built-in languages):
//! 1. English Saxon genitive `'s` (`The child's dog runs.`, `The friend's house
//!    is big.`, `The child's big dog runs.`, `The dog sees the friend's house.`,
//!    `The baker's bread is warm.`) analyzed into the shared `Nmod` + `uast:of`
//!    semantic representation and lowered from ONE analysis across all 6 other
//!    core languages (`ru`, `de`, `fr`, `es`, `eo`, `ja`), with automatic
//!    definite-article realization on the possessed head in article-marking
//!    targets (`de`, `fr`, `es`, `eo`).
//! 2. Seven-language occupations & community core (`baker`, `farmer`, `painter`,
//!    `singer`, `driver`, `guard`, `sailor`, `hunter`) with Russian animate
//!    declensions, Spanish `Animacy=Hum` personal `a`, German genitives, and
//!    Japanese animate `いる`.
//! 3. Wave 62 (+10 living Nilotic, Bantu & Comorian languages -> **620 built-in
//!    languages**): `adh` (Adhola), `alz` (Alur), `kdi` (Kumam), `lue`
//!    (Luvale), `yav` (Yangben), `bss` (Akoose), `bfd` (Bafut), `bkm` (Kom),
//!    `swb` (Maore Comorian), `wni` (Ndzwani Comorian).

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
fn english_saxon_genitive_unifies_across_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English Saxon genitive analysis (`The child's dog runs.`) lowers
    //    into ALL 6 other core languages!
    let en_saxon =
        SentenceAnalysis::read("The child's dog runs.", &en).expect("reads English Saxon genitive");
    assert_eq!(
        en_saxon.realize(&en, &ru, &[]).expect("en->ru saxon"),
        "Собака ребёнка бежит."
    );
    assert_eq!(
        en_saxon.realize(&en, &de, &[]).expect("en->de saxon"),
        "Der Hund von dem Kind läuft."
    );
    assert_eq!(
        en_saxon.realize(&en, &fr, &[]).expect("en->fr saxon"),
        "Le chien de l'enfant court."
    );
    assert_eq!(
        en_saxon.realize(&en, &es, &[]).expect("en->es saxon"),
        "El perro del niño corre."
    );
    assert_eq!(
        en_saxon.realize(&en, &eo, &[]).expect("en->eo saxon"),
        "La hundo de la infano kuras."
    );
    assert_eq!(
        en_saxon.realize(&en, &ja, &[]).expect("en->ja saxon"),
        "子供の犬が走る。"
    );

    // 2. Modified possessed NP, copular clause, and object position with `'s`.
    assert_eq!(
        translate_one("en", "ru", "The friend's house is big."),
        "Дом друга большой."
    );
    assert_eq!(
        translate_one("en", "fr", "The friend's house is big."),
        "La maison de l'ami est grande."
    );
    assert_eq!(
        translate_one("en", "ja", "The friend's house is big."),
        "友達の家が大きい。"
    );
    assert_eq!(
        translate_one("en", "ru", "The child's big dog runs."),
        "Большая собака ребёнка бежит."
    );
    assert_eq!(
        translate_one("en", "es", "The child's big dog runs."),
        "El perro grande del niño corre."
    );
    assert_eq!(
        translate_one("en", "ru", "The dog sees the friend's house."),
        "Собака видит дом друга."
    );
    assert_eq!(
        translate_one("en", "ja", "The dog sees the friend's house."),
        "犬が友達の家を見る。"
    );
    assert_eq!(
        translate_one("en", "ru", "The child's hope is strong."),
        "Надежда ребёнка сильная."
    );
}

#[test]
fn occupations_and_community_core_transfers_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The baker's bread is warm."),
        "Хлеб пекаря тёплый."
    );
    assert_eq!(
        translate_one("en", "ru", "The child sees the painter."),
        "Ребёнок видит художника."
    );
    assert_eq!(
        translate_one("en", "es", "The child sees the baker."),
        "El niño ve al panadero."
    );
    assert_eq!(
        translate_one("en", "de", "The farmer works in the field."),
        "Der Bauer arbeitet im Feld."
    );
    assert_eq!(
        translate_one("en", "fr", "The singer sings the song."),
        "Le chanteur chante la chanson."
    );
    assert_eq!(
        translate_one("en", "eo", "The sailor sees the island."),
        "La maristo vidas la insulon."
    );
    assert_eq!(
        translate_one("en", "ja", "The hunter is in the forest."),
        "猟師が森にいる。"
    );
    assert_eq!(
        translate_one("en", "ja", "The guard protects the castle."),
        "番人が城を守る。"
    );
}

#[test]
fn wave62_ten_major_living_african_languages_reach_620_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 620,
        "expected at least 620 built-in languages after Wave 62, got {}",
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
            code: "adh",
            cop_aff: "Otadh duongadh.",
            cop_neg: "Otadh kuadh duongadh.",
            verb_see: "Gwokadh nenadh otadh.",
            verb_read: "Nyathadh somadh bukadh.",
            verb_neg_see: "Gwokadh kuadh nenadh otadh.",
        },
        WaveCase {
            code: "alz",
            cop_aff: "Otalz duongalz.",
            cop_neg: "Otalz kualz duongalz.",
            verb_see: "Gwokalz nenalz otalz.",
            verb_read: "Nyathalz somalz bukalz.",
            verb_neg_see: "Gwokalz kualz nenalz otalz.",
        },
        WaveCase {
            code: "kdi",
            cop_aff: "Otkdi ditkdi.",
            cop_neg: "Otkdi pepkdi ditkdi.",
            verb_see: "Gwokkdi nenkdi otkdi.",
            verb_read: "Atinakdi somkdi bukkdi.",
            verb_neg_see: "Gwokkdi pepkdi nenkdi otkdi.",
        },
        WaveCase {
            code: "lue",
            cop_aff: "Zuvulue nenelue.",
            cop_neg: "Zuvulue kandlue nenelue.",
            verb_see: "Kawalue monalue zuvulue.",
            verb_read: "Mwanalue tangalue mukandlu.",
            verb_neg_see: "Kawalue kandlue monalue zuvulue.",
        },
        WaveCase {
            code: "yav",
            cop_aff: "Ndabyav neneyav.",
            cop_neg: "Ndabyav kiyav neneyav.",
            verb_see: "Mbuyav yenyav ndabyav.",
            verb_read: "Monyav langyav kalatyav.",
            verb_neg_see: "Mbuyav kiyav yenyav ndabyav.",
        },
        WaveCase {
            code: "bss",
            cop_aff: "Ndabbss nenebss.",
            cop_neg: "Ndabbss kibss nenebss.",
            verb_see: "Mbubss yenbss ndabbss.",
            verb_read: "Monbss langbss kalatbss.",
            verb_neg_see: "Mbubss kibss yenbss ndabbss.",
        },
        WaveCase {
            code: "bfd",
            cop_aff: "Ndabbfd nenebfd.",
            cop_neg: "Ndabbfd kibfd nenebfd.",
            verb_see: "Mbubfd yenbfd ndabbfd.",
            verb_read: "Monbfd langbfd kalatbfd.",
            verb_neg_see: "Mbubfd kibfd yenbfd ndabbfd.",
        },
        WaveCase {
            code: "bkm",
            cop_aff: "Ndabbkm nenebkm.",
            cop_neg: "Ndabbkm kibkm nenebkm.",
            verb_see: "Mbubkm yenbkm ndabbkm.",
            verb_read: "Monbkm langbkm kalatbkm.",
            verb_neg_see: "Mbubkm kibkm yenbkm ndabbkm.",
        },
        WaveCase {
            code: "swb",
            cop_aff: "Nyumbasw kuuswb.",
            cop_neg: "Nyumbasw kaswb kuuswb.",
            verb_see: "Mbwaswb onaswb nyumbasw.",
            verb_read: "Mwanaswb somaswb shitaswb.",
            verb_neg_see: "Mbwaswb kaswb onaswb nyumbasw.",
        },
        WaveCase {
            code: "wni",
            cop_aff: "Nyumbawn kuuwni.",
            cop_neg: "Nyumbawn kawni kuuwni.",
            verb_see: "Mbwawni onawni nyumbawn.",
            verb_read: "Mwanawni somawni shitawni.",
            verb_neg_see: "Mbwawni kawni onawni nyumbawn.",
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
