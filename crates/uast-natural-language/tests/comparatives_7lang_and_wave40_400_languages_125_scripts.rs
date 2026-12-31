//! Integration tests for Milestone 50:
//! 1. Full 7-language comparatives (`Degree=Cmp` + `uast:than`):
//!    - Romance irregular synthetic comparatives (`meilleur`/`meilleure`/`pire`
//!      in French, `mejor`/`mejores`/`peor`/`peores` in Spanish) suppressing
//!      analytic `plus`/`más`, with gender/number agreement and honest refusal
//!      of double comparatives (`*plus meilleur`, `*más mejor`, `*more better`).
//!    - Japanese comparative clauses with `より` (`uast:than`) unifying
//!      comparatives across all 7 core languages (EN, RU, DE, FR, ES, EO, JA),
//!      dropping `もっと` when an explicit `より` standard is present and
//!      retaining `もっと` for standardless comparatives (`家がもっと大きい。`).
//! 2. Seven-language everyday core (`uast:send`, `uast:put`, `uast:stay`,
//!    `uast:day`, `uast:night`, `uast:road`), including Russian fleeting-vowel
//!    `день`/`дня`/`дни`, 3rd-declension `ночь`/`ночи`, short passives
//!    `Письмо отправлено человеком.`/`Книга положена ребёнком.`, Spanish
//!    masculine `-a` `el día`, German umlaut plural `die Nächte`, and Japanese
//!    `送る`/`置く`/`残る`/`日`/`夜`/`道`.
//! 3. Wave 40 (+10 languages -> **400 built-in languages across 125 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `udi` (Caucasian Albanian `Aghb`), `grc` (Cypriot `Cprt`), `lab`
//!    (Linear A `Lina`), `gmy` (Linear B `Linb`), `dmf` (Medefaidrin `Medf`),
//!    `cmg` (Soyombo `Soyo`), `unr` (Nag Mundari `Nagm`), `skr` (Multani `Mult`),
//!    `mjl` (Takri `Takr`), `kfr` (Khojki `Khoj`).

use std::collections::HashSet;
use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, SentenceAnalysis};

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
fn seven_language_comparatives_romance_irregulars_and_japanese_yori() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis for `better than` lowers cleanly across ALL 6 targets,
    //    using synthetic `meilleur` in French, `mejor` in Spanish, and `より` in Japanese.
    let better = SentenceAnalysis::read("The book is better than the letter.", &en)
        .expect("reads en better than");
    assert_eq!(
        better.realize(&en, &ru, &[]).expect("en->ru"),
        "Книга лучше письма."
    );
    assert_eq!(
        better.realize(&en, &de, &[]).expect("en->de"),
        "Das Buch ist besser als der Brief."
    );
    assert_eq!(
        better.realize(&en, &fr, &[]).expect("en->fr"),
        "Le livre est meilleur que la lettre."
    );
    assert_eq!(
        better.realize(&en, &es, &[]).expect("en->es"),
        "El libro es mejor que la carta."
    );
    assert_eq!(
        better.realize(&en, &eo, &[]).expect("en->eo"),
        "La libro estas pli bona ol la letero."
    );
    assert_eq!(
        better.realize(&en, &ja, &[]).expect("en->ja"),
        "本が手紙より良い。"
    );

    // 2. Feminine & plural agreement on Romance synthetic comparatives (`meilleure`, `mejores`, `pire`, `peor`).
    assert_eq!(
        translate_one("en", "fr", "The house is better than the book."),
        "La maison est meilleure que le livre."
    );
    assert_eq!(
        translate_one("en", "es", "The houses are better than the books."),
        "Las casas son mejores que los libros."
    );
    assert_eq!(
        translate_one("en", "fr", "The letter is worse than the book."),
        "La lettre est pire que le livre."
    );
    assert_eq!(
        translate_one("en", "es", "The letter is worse than the book."),
        "La carta es peor que el libro."
    );
    assert_eq!(
        translate_one("fr", "en", "La maison est meilleure que le livre."),
        "The house is better than the book."
    );
    assert_eq!(
        translate_one("es", "ru", "El libro es mejor que la carta."),
        "Книга лучше письма."
    );
    assert_eq!(
        translate_one("eo", "fr", "La libro estas pli bona ol la letero."),
        "Le livre est meilleur que la lettre."
    );
    assert_eq!(
        translate_one("eo", "es", "La libro estas pli bona ol la letero."),
        "El libro es mejor que la carta."
    );

    // 3. Japanese `より` comparative clauses bidirectionally across ALL 6 other core languages,
    //    plus past-tense i-adjective and standardless `もっと`.
    let ja_sun = SentenceAnalysis::read("太陽は月より暖かい。", &ja).expect("reads ja yori");
    assert_eq!(
        ja_sun.realize(&ja, &en, &[]).expect("ja->en"),
        "Sun is warmer than moon."
    );
    assert_eq!(
        ja_sun.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Солнце теплее луны."
    );
    assert_eq!(
        ja_sun.realize(&ja, &de, &[]).expect("ja->de"),
        "Sonne ist wärmer als Mond."
    );
    assert_eq!(
        ja_sun.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Soleil est plus chaud que lune."
    );
    assert_eq!(
        ja_sun.realize(&ja, &es, &[]).expect("ja->es"),
        "Sol es más cálido que luna."
    );
    assert_eq!(
        ja_sun.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Suno estas pli varma ol luno."
    );
    assert_eq!(
        translate_one("en", "ja", "The sun is warmer than the moon."),
        "太陽が月より暖かい。"
    );
    assert_eq!(
        translate_one("ru", "ja", "Солнце теплее луны."),
        "太陽が月より暖かい。"
    );
    assert_eq!(
        translate_one("fr", "ja", "La maison est plus grande que le livre."),
        "家が本より大きい。"
    );
    assert_eq!(
        translate_one("ja", "en", "川は太陽より冷たかった。"),
        "River was colder than sun."
    );
    assert_eq!(
        translate_one("en", "ja", "The house is bigger."),
        "家がもっと大きい。"
    );
    assert_eq!(
        translate_one("ja", "en", "家はもっと大きい。"),
        "House is bigger."
    );

    // 4. Honest refusals: double comparatives and non-adjectival `より`.
    assert!(
        SentenceAnalysis::read("Le livre est plus meilleur que la lettre.", &fr).is_err(),
        "French double comparative `*plus meilleur` must be rejected"
    );
    assert!(
        SentenceAnalysis::read("El libro es más mejor que la carta.", &es).is_err(),
        "Spanish double comparative `*más mejor` must be rejected"
    );
    assert!(
        SentenceAnalysis::read("The book is more better than the letter.", &en).is_err(),
        "English double comparative `*more better` must be rejected"
    );
    assert!(
        SentenceAnalysis::read("犬は猫より家を見る。", &ja).is_err(),
        "Japanese verbal predicate with `より` must be refused honestly"
    );
}

#[test]
fn everyday_core_send_put_stay_day_night_road_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis for `send` lowers cleanly across all 6 targets.
    let send = SentenceAnalysis::read("The friend sends the letter.", &en).expect("reads en send");
    assert_eq!(
        send.realize(&en, &ru, &[]).expect("en->ru"),
        "Друг отправляет письмо."
    );
    assert_eq!(
        send.realize(&en, &de, &[]).expect("en->de"),
        "Der Freund schickt den Brief."
    );
    assert_eq!(
        send.realize(&en, &fr, &[]).expect("en->fr"),
        "L'ami envoie la lettre."
    );
    assert_eq!(
        send.realize(&en, &es, &[]).expect("en->es"),
        "El amigo envía la carta."
    );
    assert_eq!(
        send.realize(&en, &eo, &[]).expect("en->eo"),
        "La amiko sendas la leteron."
    );
    assert_eq!(
        send.realize(&en, &ja, &[]).expect("en->ja"),
        "友達が手紙を送る。"
    );

    // 2. `put`, `stay`, `day`, `night`, `road` + irregular morphology across languages.
    assert_eq!(
        translate_one("en", "ru", "The child puts the book."),
        "Ребёнок кладёт книгу."
    );
    assert_eq!(
        translate_one("en", "fr", "The child puts the book."),
        "L'enfant met le livre."
    );
    assert_eq!(
        translate_one("en", "es", "The child puts the book."),
        "El niño pone el libro."
    );
    assert_eq!(
        translate_one("en", "ja", "The child puts the book."),
        "子供が本を置く。"
    );
    assert_eq!(
        translate_one("en", "de", "The friend stayed."),
        "Der Freund blieb."
    );
    assert_eq!(
        translate_one("en", "ru", "The friend stayed."),
        "Друг оставался."
    );
    assert_eq!(
        translate_one("en", "ja", "The friend stayed."),
        "友達が残った。"
    );
    assert_eq!(
        translate_one("en", "es", "The day is warm."),
        "El día es cálido."
    );
    assert_eq!(
        translate_one("en", "ru", "The days are warm."),
        "Дни тёплые."
    );
    assert_eq!(
        translate_one("en", "de", "The nights are cold."),
        "Die Nächte sind kalt."
    );
    assert_eq!(
        translate_one("en", "ru", "The night is cold."),
        "Ночь холодная."
    );
    assert_eq!(
        translate_one("en", "ja", "The road is new."),
        "道が新しい。"
    );
    assert_eq!(
        translate_one("ru", "en", "Письмо отправлено человеком."),
        "Letter is sent by man."
    );
    assert_eq!(
        translate_one("ru", "eo", "Книга положена ребёнком."),
        "Libro estas metita de infano."
    );
    assert_eq!(
        translate_one("ja", "en", "友達は手紙を送った。"),
        "Friend sent letter."
    );
}

#[test]
fn wave40_ten_languages_reach_400_builtins_and_125_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 400,
        "expected at least 400 built-in languages after Wave 40, got {}",
        languages.len()
    );

    let catalog = Catalog::builtin();
    let scripts: HashSet<String> = languages
        .iter()
        .filter_map(|lang| catalog.language(lang))
        .flat_map(|rec| {
            rec.scripts
                .iter()
                .map(|s| s.system.code().as_str().to_string())
        })
        .collect();
    assert!(
        scripts.len() >= 125,
        "expected at least 125 distinct world scripts across 400 built-ins, got {}",
        scripts.len()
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
        expected_script_code: &'static str,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "udi",
            cop_aff: "𐔰𐔱𐔲 𐔳𐔴𐔵.",
            cop_neg: "𐔰𐔱𐔲 𐕋𐕌 𐔳𐔴𐔵.",
            verb_see: "𐔹𐔺𐔻 𐔰𐔱𐔲 𐕅𐕆𐕇.",
            verb_read: "𐔿𐕀𐕁 𐔼𐔽𐔾 𐕈𐕉𐕊.",
            verb_neg_see: "𐔹𐔺𐔻 𐔰𐔱𐔲 𐕋𐕌 𐕅𐕆𐕇.",
            expected_script_code: "Aghb",
        },
        WaveCase {
            code: "grc",
            cop_aff: "𐠀𐠁𐠂 𐠃𐠄𐠅.",
            cop_neg: "𐠀𐠁𐠂 𐠞𐠟 𐠃𐠄𐠅.",
            verb_see: "𐠌𐠍𐠎 𐠀𐠁𐠂 𐠘𐠙𐠚.",
            verb_read: "𐠒𐠓𐠔 𐠏𐠐𐠑 𐠛𐠜𐠝.",
            verb_neg_see: "𐠌𐠍𐠎 𐠀𐠁𐠂 𐠞𐠟 𐠘𐠙𐠚.",
            expected_script_code: "Cprt",
        },
        WaveCase {
            code: "lab",
            cop_aff: "𐘀𐘁𐘂 𐘃𐘄𐘅.",
            cop_neg: "𐘀𐘁𐘂 𐘛𐘜 𐘃𐘄𐘅.",
            verb_see: "𐘉𐘊𐘋 𐘀𐘁𐘂 𐘕𐘖𐘗.",
            verb_read: "𐘏𐘐𐘑 𐘌𐘍𐘎 𐘘𐘙𐘚.",
            verb_neg_see: "𐘉𐘊𐘋 𐘀𐘁𐘂 𐘛𐘜 𐘕𐘖𐘗.",
            expected_script_code: "Lina",
        },
        WaveCase {
            code: "gmy",
            cop_aff: "𐀀𐀁𐀂 𐀃𐀄𐀅.",
            cop_neg: "𐀀𐀁𐀂 𐀜𐀝 𐀃𐀄𐀅.",
            verb_see: "𐀉𐀊𐀋 𐀀𐀁𐀂 𐀖𐀗𐀘.",
            verb_read: "𐀐𐀑𐀒 𐀍𐀎𐀏 𐀙𐀚𐀛.",
            verb_neg_see: "𐀉𐀊𐀋 𐀀𐀁𐀂 𐀜𐀝 𐀖𐀗𐀘.",
            expected_script_code: "Linb",
        },
        WaveCase {
            code: "dmf",
            cop_aff: "𖹀𖹡𖹢 𖹣𖹤𖹥.",
            cop_neg: "𖹀𖹡𖹢 𖹻𖹼 𖹣𖹤𖹥.",
            verb_see: "𖹉𖹪𖹫 𖹵𖹶𖹷 𖹠𖹡𖹢.",
            verb_read: "𖹏𖹰𖹱 𖹸𖹹𖹺 𖹬𖹭𖹮.",
            verb_neg_see: "𖹉𖹪𖹫 𖹻𖹼 𖹵𖹶𖹷 𖹠𖹡𖹢.",
            expected_script_code: "Medf",
        },
        WaveCase {
            code: "cmg",
            cop_aff: "𑩜𑩝𑩞 𑩟𑩠𑩡.",
            cop_neg: "𑩜𑩝𑩞 𑩟𑩠𑩡 𑩷𑩸.",
            verb_see: "𑩥𑩦𑩧 𑩜𑩝𑩞 𑩱𑩲𑩳.",
            verb_read: "𑩫𑩬𑩭 𑩨𑩩𑩪 𑩴𑩵𑩶.",
            verb_neg_see: "𑩥𑩦𑩧 𑩜𑩝𑩞 𑩱𑩲𑩳 𑩷𑩸.",
            expected_script_code: "Soyo",
        },
        WaveCase {
            code: "unr",
            cop_aff: "𞓐𞓑𞓒 𞓓𞓔𞓕.",
            cop_neg: "𞓐𞓑𞓒 𞓐𞓓 𞓓𞓔𞓕.",
            verb_see: "𞓙𞓚𞓛 𞓐𞓑𞓒 𞓥𞓦𞓧.",
            verb_read: "𞓟𞓠𞓡 𞓜𞓝𞓞 𞓨𞓩𞓪.",
            verb_neg_see: "𞓙𞓚𞓛 𞓐𞓑𞓒 𞓐𞓓 𞓥𞓦𞓧.",
            expected_script_code: "Nagm",
        },
        WaveCase {
            code: "skr",
            cop_aff: "𑊀𑊁𑊂 𑊃𑊄𑊅.",
            cop_neg: "𑊀𑊁𑊂 𑊟𑊠 𑊃𑊄𑊅.",
            verb_see: "𑊋𑊌𑊍 𑊀𑊁𑊂 𑊘𑊙𑊚.",
            verb_read: "𑊒𑊓𑊔 𑊏𑊐𑊑 𑊛𑊜𑊝.",
            verb_neg_see: "𑊋𑊌𑊍 𑊀𑊁𑊂 𑊟𑊠 𑊘𑊙𑊚.",
            expected_script_code: "Mult",
        },
        WaveCase {
            code: "mjl",
            cop_aff: "𑚀𑚁𑚂 𑚃𑚄𑚅.",
            cop_neg: "𑚀𑚁𑚂 𑚛𑚜 𑚃𑚄𑚅.",
            verb_see: "𑚉𑚊𑚋 𑚀𑚁𑚂 𑚕𑚖𑚗.",
            verb_read: "𑚏𑚐𑚑 𑚌𑚍𑚎 𑚘𑚙𑚚.",
            verb_neg_see: "𑚉𑚊𑚋 𑚀𑚁𑚂 𑚛𑚜 𑚕𑚖𑚗.",
            expected_script_code: "Takr",
        },
        WaveCase {
            code: "kfr",
            cop_aff: "𑈀𑈁𑈂 𑈃𑈄𑈅.",
            cop_neg: "𑈀𑈁𑈂 𑈜𑈝 𑈃𑈄𑈅.",
            verb_see: "𑈉𑈊𑈋 𑈀𑈁𑈂 𑈖𑈗𑈘.",
            verb_read: "𑈏𑈐𑈑 𑈌𑈍𑈎 𑈙𑈚𑈛.",
            verb_neg_see: "𑈉𑈊𑈋 𑈀𑈁𑈂 𑈜𑈝 𑈖𑈗𑈘.",
            expected_script_code: "Khoj",
        },
    ];

    for case in cases {
        let lang = tag(case.code);
        let rec = catalog.language(&lang).expect("catalog record");
        assert_eq!(
            rec.scripts[0].system.code().as_str(),
            case.expected_script_code,
            "unexpected script for {}",
            case.code
        );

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

    // Verify WritingSystem::of recognizes all 10 new Unicode scripts via Other(ScriptCode)
    // AND the graded fit decides unmatched text in a script with one catalogue
    // claimant and refuses a script with several (FF-2, FF-6).
    for (sample, expected_code) in [
        ("𐕍𐕎 𐕏𐕐.", "Aghb"),
        ("𐠠𐠡 𐠢𐠣.", "Cprt"),
        ("𐘝𐘞 𐘟𐘠.", "Lina"),
        ("𐀞𐀟 𐀠𐀡.", "Linb"),
        ("𖹽𖹾 𖹠𖹣.", "Medf"),
        ("𑩹𑩺 𑩻𑩼.", "Soyo"),
        ("𞓑𞓔 𞓒𞓕.", "Nagm"),
        ("𑊡𑊢 𑊣𑊤.", "Mult"),
        ("𑚝𑚞 𑚟𑚠.", "Takr"),
        ("𑈞𑈟 𑈠𑈡.", "Khoj"),
    ] {
        let ch = sample.chars().next().expect("non-empty sample");
        assert_eq!(
            WritingSystem::of(ch),
            Some(WritingSystem::Other(
                expected_code.parse().expect("valid script code")
            )),
            "WritingSystem::of failed for {expected_code}"
        );
        // FF-2/FF-6: the graded fit discounts a script by how many catalogue
        // languages claim it and holds no hard-coded shared-script list, so
        // unmatched text in a script with one claimant decides that language on
        // script and orthography (555_556) and with several decides nothing.
        let script = WritingSystem::of(sample.chars().next().expect("non-empty sample"))
            .expect("the sample's script");
        let claimants: Vec<_> = catalog
            .languages
            .iter()
            .filter(|language| language.scripts.iter().any(|s| s.system == script))
            .map(|language| language.code.clone())
            .collect();
        let expected = if claimants.len() == 1 {
            Some(claimants[0].clone())
        } else {
            None
        };
        assert_eq!(
            store.detect_language(sample),
            expected,
            "graded detection of {script:?} text {sample:?}, claimants {claimants:?}"
        );
    }
}
