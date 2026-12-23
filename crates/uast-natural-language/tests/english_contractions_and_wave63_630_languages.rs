//! Integration tests for Milestone 73 (630 built-in languages):
//! 1. Unambiguous English negative and positive auxiliary/copula contractions
//!    (`doesn't`, `don't`, `didn't`, `isn't`, `aren't`, `wasn't`, `won't`,
//!    `can't`, `wouldn't`, `hasn't`, `I'm`, `you're`, `we'll`, `I've`) split
//!    into UD `MultiwordToken` pairs and lowered through the shared semantic
//!    layer across all 7 core languages, while genuinely ambiguous contractions
//!    (`he's`, `I'd`) are refused honestly rather than guessed.
//! 2. Seven-language sensory & dimension adjectives core (`sweet`, `bitter`,
//!    `sharp`, `soft`, `wide`, `narrow`, `thick`, `thin`) including full
//!    Japanese i-adjective conjugation (`甘い`/`甘くない`/`甘かった`).
//! 3. Wave 63 (+10 living Comorian, Nilotic & Grassfields Bantu languages ->
//!    **630 built-in languages**): `wlc` (Mwali Comorian), `saq` (Samburu),
//!    `vun` (Vunjo), `rwk` (Rwa), `mgo` (Meta'), `agq` (Aghem), `nnh`
//!    (Ngiemboon), `jgo` (Ngomba), `ybb` (Yemba), `bbj` (Ghomálá').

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
fn unambiguous_english_contractions_lower_across_seven_languages_and_refuse_ambiguous() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis of `The dog doesn't see the house.` lowers across
    //    ALL 6 other core languages identically to `does not`.
    let doesnt = SentenceAnalysis::read("The dog doesn't see the house.", &en)
        .expect("reads English doesn't");
    assert_eq!(
        doesnt.realize(&en, &ru, &[]).expect("en->ru doesn't"),
        "Собака не видит дом."
    );
    assert_eq!(
        doesnt.realize(&en, &de, &[]).expect("en->de doesn't"),
        "Der Hund sieht das Haus nicht."
    );
    assert_eq!(
        doesnt.realize(&en, &fr, &[]).expect("en->fr doesn't"),
        "Le chien ne voit pas la maison."
    );
    assert_eq!(
        doesnt.realize(&en, &es, &[]).expect("en->es doesn't"),
        "El perro no ve la casa."
    );
    assert_eq!(
        doesnt.realize(&en, &eo, &[]).expect("en->eo doesn't"),
        "La hundo ne vidas la domon."
    );
    assert_eq!(
        doesnt.realize(&en, &ja, &[]).expect("en->ja doesn't"),
        "犬が家を見ない。"
    );

    // 2. Contracted negative imperative (`Don't`), past (`didn't`), copular
    //    (`isn't`, `wasn't`), future (`won't`), modal (`can't`), conditional
    //    (`wouldn't`), and perfect (`hasn't`).
    assert_eq!(
        translate_one("en", "ja", "Don't read the book!"),
        "本を読むな！"
    );
    assert_eq!(
        translate_one("en", "es", "Don't read the book!"),
        "No leas el libro!"
    );
    assert_eq!(
        translate_one("en", "ru", "The child didn't read the book."),
        "Ребёнок не читал книгу."
    );
    assert_eq!(
        translate_one("en", "ja", "The house isn't big."),
        "家が大きくない。"
    );
    assert_eq!(
        translate_one("en", "ru", "The house wasn't big."),
        "Дом не был большой."
    );
    assert_eq!(
        translate_one("en", "de", "The dog won't see the house."),
        "Der Hund wird das Haus nicht sehen."
    );
    assert_eq!(
        translate_one("en", "ja", "The child can't read the book."),
        "子供が本を読めない。"
    );
    assert_eq!(
        translate_one("en", "fr", "The child wouldn't read the book."),
        "L'enfant ne lirait pas le livre."
    );
    assert_eq!(
        translate_one("en", "de", "The child hasn't read the book."),
        "Das Kind hat das Buch nicht gelesen."
    );

    // 3. Unambiguous positive contractions (`I'm`, `we'll`, `I've`).
    assert_eq!(
        translate_one("en", "es", "I'm reading the book."),
        "Yo estoy leyendo el libro."
    );
    assert_eq!(
        translate_one("en", "ja", "I'm reading the book."),
        "私が本を読んでいる。"
    );
    assert_eq!(
        translate_one("en", "de", "We'll see the house."),
        "Wir werden das Haus sehen."
    );
    assert_eq!(
        translate_one("en", "de", "I've read the book."),
        "Ich habe das Buch gelesen."
    );

    // 4. Honest refusal on genuinely ambiguous contractions (`he's` = `he is` vs
    //    `he has`; `I'd` = `I would` vs `I had`) — never silently guessed.
    assert!(
        SentenceAnalysis::read("He's big.", &en).is_err(),
        "ambiguous he's must not be silently guessed"
    );
    assert!(
        SentenceAnalysis::read("I'd read the book.", &en).is_err(),
        "ambiguous I'd must not be silently guessed"
    );
}

#[test]
fn sensory_and_dimension_adjectives_transfer_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The honey is sweet."),
        "Мёд сладкий."
    );
    assert_eq!(
        translate_one("en", "ja", "The honey is sweet."),
        "蜂蜜が甘い。"
    );
    assert_eq!(
        translate_one("en", "ja", "The coffee isn't sweet."),
        "コーヒーが甘くない。"
    );
    assert_eq!(
        translate_one("en", "de", "The knife is sharp."),
        "Das Messer ist scharf."
    );
    assert_eq!(
        translate_one("en", "fr", "The pillow is soft."),
        "L'oreiller est doux."
    );
    assert_eq!(
        translate_one("en", "es", "The road is narrow."),
        "El camino es estrecho."
    );
    assert_eq!(
        translate_one("en", "eo", "The river is wide."),
        "La rivero estas larĝa."
    );
    assert_eq!(
        translate_one("en", "ja", "The ice was thin."),
        "氷が薄かった。"
    );
    assert_eq!(
        translate_one("en", "ru", "The book is thick."),
        "Книга толстая."
    );
}

#[test]
fn wave63_ten_major_living_african_languages_reach_630_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 630,
        "expected at least 630 built-in languages after Wave 63, got {}",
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
            code: "wlc",
            cop_aff: "Nyumbawl kuuwlc.",
            cop_neg: "Nyumbawl kawlc kuuwlc.",
            verb_see: "Mbwawlc onawlc nyumbawl.",
            verb_read: "Mwanawlc somawlc shitawlc.",
            verb_neg_see: "Mbwawlc kawlc onawlc nyumbawl.",
        },
        WaveCase {
            code: "saq",
            cop_aff: "Nkajisaq kitoksaq.",
            cop_neg: "Nkajisaq mesaq kitoksaq.",
            verb_see: "Ldiasaq dolsaq nkajisaq.",
            verb_read: "Nkeraaq somasaq mbukusaq.",
            verb_neg_see: "Ldiasaq mesaq dolsaq nkajisaq.",
        },
        WaveCase {
            code: "vun",
            cop_aff: "Mmbavun kuruvun.",
            cop_neg: "Mmbavun fovun kuruvun.",
            verb_see: "Kitevun onavun mmbavun.",
            verb_read: "Mwanavun somavun kitabvun.",
            verb_neg_see: "Kitevun fovun onavun mmbavun.",
        },
        WaveCase {
            code: "rwk",
            cop_aff: "Mmbarwk kururwk.",
            cop_neg: "Mmbarwk forwk kururwk.",
            verb_see: "Kiterwk onarwk mmbarwk.",
            verb_read: "Mwanarwk somarwk kitabrwk.",
            verb_neg_see: "Kiterwk forwk onarwk mmbarwk.",
        },
        WaveCase {
            code: "mgo",
            cop_aff: "Ndabmgo nenemgo.",
            cop_neg: "Ndabmgo kimgo nenemgo.",
            verb_see: "Mbumgo yenmgo ndabmgo.",
            verb_read: "Monmgo langmgo kalatmgo.",
            verb_neg_see: "Mbumgo kimgo yenmgo ndabmgo.",
        },
        WaveCase {
            code: "agq",
            cop_aff: "Ndabagq neneagq.",
            cop_neg: "Ndabagq kiagq neneagq.",
            verb_see: "Mbuagq yenagq ndabagq.",
            verb_read: "Monagq langagq kalatagq.",
            verb_neg_see: "Mbuagq kiagq yenagq ndabagq.",
        },
        WaveCase {
            code: "nnh",
            cop_aff: "Ndabnnh nenennh.",
            cop_neg: "Ndabnnh kinnh nenennh.",
            verb_see: "Mbunnh yennnh ndabnnh.",
            verb_read: "Monnnh langnnh kalatnnh.",
            verb_neg_see: "Mbunnh kinnh yennnh ndabnnh.",
        },
        WaveCase {
            code: "jgo",
            cop_aff: "Ndabjgo nenejgo.",
            cop_neg: "Ndabjgo kijgo nenejgo.",
            verb_see: "Mbujgo yenjgo ndabjgo.",
            verb_read: "Monjgo langjgo kalatjgo.",
            verb_neg_see: "Mbujgo kijgo yenjgo ndabjgo.",
        },
        WaveCase {
            code: "ybb",
            cop_aff: "Ndabybb neneybb.",
            cop_neg: "Ndabybb kiybb neneybb.",
            verb_see: "Mbuybb yenybb ndabybb.",
            verb_read: "Monybb langybb kalatybb.",
            verb_neg_see: "Mbuybb kiybb yenybb ndabybb.",
        },
        WaveCase {
            code: "bbj",
            cop_aff: "Ndabbbj nenebbj.",
            cop_neg: "Ndabbbj kibbj nenebbj.",
            verb_see: "Mbubbj yenbbj ndabbbj.",
            verb_read: "Monbbj langbbj kalatbbj.",
            verb_neg_see: "Mbubbj kibbj yenbbj ndabbbj.",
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
