//! Milestone 35 integration tests:
//! 1. French indirect `what` clauses (`ce que` / `ce qu'il` for object,
//!    `ce qui` for subject) transferring bidirectionally across EN, RU, DE,
//!    FR, ES, EO through the shared semantic representation, while keeping
//!    bare `qui` (`who`), demonstrative `ce` (`ce livre`), and direct-question
//!    subject `what` refusal (`qu'est-ce qui`) exact.
//! 2. Wave-25 built-in world languages (`240 -> 250` built-ins, including the
//!    37th and 38th world scripts Tai Viet and Cham):
//!    `blt`, `cjm`, `rn`, `lu`, `ng`, `kj`, `ik`, `gil`, `ho`, `nr`.

use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let src = tag(from);
    let dst = tag(to);
    SentenceAnalysis::read(text, &src)
        .unwrap_or_else(|e| panic!("read({from}, {text:?}) failed: {e}"))
        .realize(&src, &dst, &[])
        .unwrap_or_else(|e| panic!("realize({from}->{to}, {text:?}) failed: {e}"))
}

#[test]
fn french_indirect_ce_que_and_ce_qui_transfer_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Object indirect `what` (`ce que` / `ce qu'il`) from English into French
    //    and one French analysis lowered to all other 5 targets without reparsing.
    assert_eq!(
        translate_one("en", "fr", "The child knows what the dog sees."),
        "L'enfant sait ce que le chien voit."
    );
    assert_eq!(
        translate_one("en", "fr", "The child knows what he sees."),
        "L'enfant sait ce qu'il voit."
    );
    assert_eq!(
        translate_one("en", "fr", "The child knows what the dog wants to see."),
        "L'enfant sait ce que le chien veut voir."
    );

    let fr_ce_que = SentenceAnalysis::read("L'enfant sait ce que le chien voit.", &fr)
        .expect("reads French ce que");
    assert_eq!(
        fr_ce_que.realize(&fr, &en, &[]).expect("fr->en ce que"),
        "The child knows what the dog sees."
    );
    assert_eq!(
        fr_ce_que.realize(&fr, &ru, &[]).expect("fr->ru ce que"),
        "Ребёнок знает, что собака видит."
    );
    assert_eq!(
        fr_ce_que.realize(&fr, &de, &[]).expect("fr->de ce que"),
        "Das Kind weiß, was der Hund sieht."
    );
    assert_eq!(
        fr_ce_que.realize(&fr, &es, &[]).expect("fr->es ce que"),
        "El niño sabe qué ve el perro."
    );
    assert_eq!(
        fr_ce_que.realize(&fr, &eo, &[]).expect("fr->eo ce que"),
        "La infano scias kion la hundo vidas."
    );

    // Elided `ce qu'il` parses (`qu'` -> `que`) and round-trips cleanly, and
    // stylistic inversion `ce que voit le chien` also parses cleanly.
    assert_eq!(
        translate_one("fr", "fr", "L'enfant sait ce qu'il voit."),
        "L'enfant sait ce qu'il voit."
    );
    assert_eq!(
        translate_one("fr", "en", "L'enfant sait ce que voit le chien."),
        "The child knows what the dog sees."
    );

    // 2. Subject indirect `what` (`ce qui`) for verbal and copular clauses.
    assert_eq!(
        translate_one("en", "fr", "The child knows what sees the house."),
        "L'enfant sait ce qui voit la maison."
    );
    assert_eq!(
        translate_one("en", "fr", "The child knows what is big."),
        "L'enfant sait ce qui est grand."
    );

    let fr_ce_qui = SentenceAnalysis::read("L'enfant sait ce qui voit la maison.", &fr)
        .expect("reads French ce qui");
    assert_eq!(
        fr_ce_qui.realize(&fr, &en, &[]).expect("fr->en ce qui"),
        "The child knows what sees the house."
    );
    assert_eq!(
        fr_ce_qui.realize(&fr, &ru, &[]).expect("fr->ru ce qui"),
        "Ребёнок знает, что видит дом."
    );
    assert_eq!(
        fr_ce_qui.realize(&fr, &de, &[]).expect("fr->de ce qui"),
        "Das Kind weiß, was das Haus sieht."
    );
    assert_eq!(
        fr_ce_qui.realize(&fr, &es, &[]).expect("fr->es ce qui"),
        "El niño sabe qué ve la casa."
    );
    assert_eq!(
        fr_ce_qui.realize(&fr, &eo, &[]).expect("fr->eo ce qui"),
        "La infano scias kio vidas la domon."
    );
    assert_eq!(
        translate_one("fr", "en", "L'enfant sait ce qui est grand."),
        "The child knows what is big."
    );

    // 3. No ambiguity regressions on bare `qui` (`who`), demonstrative `ce`,
    //    declarative `que` (`that`), and honest refusal on direct subject `what`.
    assert_eq!(
        translate_one("fr", "en", "L'enfant sait qui voit la maison."),
        "The child knows who sees the house."
    );
    assert_eq!(
        translate_one("fr", "en", "Qui voit la maison?"),
        "Who sees the house?"
    );
    assert_eq!(
        translate_one("en", "fr", "This book is big."),
        "Ce livre est grand."
    );
    assert_eq!(
        translate_one("fr", "fr", "Ce livre est grand."),
        "Ce livre est grand."
    );
    assert_eq!(
        translate_one("fr", "en", "L'enfant sait que le chien lit."),
        "The child knows that the dog reads."
    );
    let en_direct_what_subj =
        SentenceAnalysis::read("What sees the house?", &en).expect("reads What sees the house?");
    assert!(
        en_direct_what_subj.realize(&en, &fr, &[]).is_err(),
        "French direct subject `what` (`qu'est-ce qui`) must stay honestly refused"
    );
}

#[test]
fn wave25_ten_languages_reach_250_builtins_and_38_world_scripts() {
    let languages = LanguageProfile::languages();
    assert_eq!(
        languages.len(),
        250,
        "expected 250 built-in languages after Wave 25, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let catalog = Catalog::builtin();
    let store = PackStore::with_builtins();

    let cases: &[(&str, &str, &str, &str, &str, WritingSystem)] = &[
        (
            "blt",
            "ꪬꪷꪙ ꪤꪻ꪿.",
            "ꪬꪷꪙ ꪚ꪿ ꪤꪻ꪿.",
            "ꪣꪱ ꪹꪬꪙ ꪬꪷꪙ.",
            "ꪨꪴꪀ ꪯꪱꪙ꪿ ꪜꪰꪚ.",
            WritingSystem::TaiViet,
        ),
        (
            "cjm",
            "ꨧꩃ ꨚꨴꨯꩃ.",
            "ꨧꩃ ꨀꨯꨨ ꨚꨴꨯꩃ.",
            "ꨀꨧꨭ ꨝꨭꨨ ꨧꩃ.",
            "ꨀꨘꩀ ꨝꨌ ꨀꨆꨴ.",
            WritingSystem::Cham,
        ),
        (
            "rn",
            "Urugo ni runini.",
            "Urugo si runini.",
            "Imbwa irabona urugo.",
            "Umwana arasoma igitabu.",
            WritingSystem::Latin,
        ),
        (
            "lu",
            "Njibo udi mukata.",
            "Njibo kadipo mukata.",
            "Mbwa umona njibo.",
            "Mwana utanga mukanda.",
            WritingSystem::Latin,
        ),
        (
            "ng",
            "Egumbo oli enene.",
            "Egumbo kali enene.",
            "Ombwa omono egumbo.",
            "Okanona olesha embo.",
            WritingSystem::Latin,
        ),
        (
            "kj",
            "Eumbo oli linene.",
            "Eumbo hali linene.",
            "Ombwa taiwete eumbo.",
            "Okaana tailesha embo.",
            WritingSystem::Latin,
        ),
        (
            "ik",
            "Iglu aŋiruq.",
            "Iglu aŋiruq naagga.",
            "Qimmiq iglu qiniqtuq.",
            "Qituŋaq atugaaq atuqtuq.",
            WritingSystem::Latin,
        ),
        (
            "gil",
            "Bubura te bata.",
            "Tiaki bubura te bata.",
            "Nora te kamea te bata.",
            "Wareka te ataei te boki.",
            WritingSystem::Latin,
        ),
        (
            "ho",
            "Ruma be bada.",
            "Ruma be bada lasi.",
            "Sisia itaia ruma.",
            "Natuna duahia buka.",
            WritingSystem::Latin,
        ),
        (
            "nr",
            "Ikhaya likulu.",
            "Ikhaya ali likulu.",
            "Inja ibona ikhaya.",
            "Umntwana ufunda ibhuku.",
            WritingSystem::Latin,
        ),
    ];

    for &(code, cop_aff, cop_neg, verb_see, verb_read, ref expected_script) in cases {
        let lang = tag(code);
        assert_eq!(
            translate_one("en", code, "The house is big."),
            cop_aff,
            "en -> {code} copular affirmative"
        );
        assert_eq!(
            translate_one("en", code, "The house is not big."),
            cop_neg,
            "en -> {code} copular negative"
        );
        assert_eq!(
            translate_one("en", code, "The dog sees the house."),
            verb_see,
            "en -> {code} transitive see"
        );
        assert_eq!(
            translate_one("en", code, "The child reads the book."),
            verb_read,
            "en -> {code} transitive read"
        );

        // Verify negative copular round-trips back to English for every Wave-25 language.
        let neg_back = translate_one(code, "en", cop_neg);
        assert!(
            matches!(
                neg_back.as_str(),
                "The house is not big." | "House is not big."
            ),
            "{code} -> en copular negative round-trip was {neg_back:?}"
        );

        // One source analysis lowers to multiple targets (`en` and `zh`).
        let analyzed_cop = SentenceAnalysis::read(cop_aff, &lang)
            .unwrap_or_else(|e| panic!("read({code}, {cop_aff:?}) failed: {e}"));
        let en_cop = analyzed_cop
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("{code} -> en copular failed: {e}"));
        assert!(
            matches!(en_cop.as_str(), "The house is big." | "House is big."),
            "{code} -> en copular was {en_cop:?}"
        );
        assert_eq!(
            analyzed_cop
                .realize(&lang, &zh, &[])
                .unwrap_or_else(|e| panic!("{code} -> zh copular failed: {e}")),
            "房子是大。",
            "{code} -> zh copular"
        );

        let analyzed_see = SentenceAnalysis::read(verb_see, &lang)
            .unwrap_or_else(|e| panic!("read({code}, {verb_see:?}) failed: {e}"));
        let en_see = analyzed_see
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("{code} -> en see failed: {e}"));
        assert!(
            matches!(
                en_see.as_str(),
                "The dog sees the house." | "Dog sees house."
            ),
            "{code} -> en see was {en_see:?}"
        );
        assert_eq!(
            analyzed_see
                .realize(&lang, &zh, &[])
                .unwrap_or_else(|e| panic!("{code} -> zh see failed: {e}")),
            "狗看房子。",
            "{code} -> zh see"
        );

        // Auto-detection identifies the language and its writing system.
        let detected = store
            .detect_language(verb_see)
            .unwrap_or_else(|| panic!("expected detection for {verb_see:?} ({code})"));
        assert_eq!(
            detected.as_str(),
            code,
            "auto-detect failed for {code} on {verb_see:?}: got {:?}",
            detected
        );
        let record = catalog
            .languages
            .iter()
            .find(|lang| lang.code.as_str() == code)
            .unwrap_or_else(|| panic!("missing catalog record for {code}"));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(expected_script),
            "unexpected script for {code}"
        );
    }
}
