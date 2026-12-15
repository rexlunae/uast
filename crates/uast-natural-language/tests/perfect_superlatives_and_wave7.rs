//! Milestone 17 integration tests:
//! - Part A: Perfect aspect (`Aspect=Perf`, `uast:have_aux` + active past
//!   participle <-> synthetic Russian perfective past `увидел`/`прочитал`),
//!   pluperfect (`had`/`hatte`/`avait`/`había`) distinctness and honest Russian
//!   pluperfect refusal.
//! - Part B: Synthetic <-> analytic superlatives (`Degree=Sup`, `uast:most`,
//!   Russian agreeing `самый`, French repeated-article `la plus`, Spanish
//!   definite `más`, Esperanto `plej`) with honest refusal when unsupported.

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn perfect_aspect_and_pluperfect_cross_translate_honestly() {
    let en = tag("en");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let ru = tag("ru");
    let az = tag("az");

    // 1. One English present-perfect analysis lowers to analytic DE/FR/ES and
    //    synthetic Russian perfective past without reparsing.
    let pres_perf =
        SentenceAnalysis::read("The dog has seen the house.", &en).expect("reads en present perf");
    assert_eq!(
        pres_perf.realize(&en, &de, &[]).expect("en->de perf"),
        "Der Hund hat das Haus gesehen."
    );
    assert_eq!(
        pres_perf.realize(&en, &fr, &[]).expect("en->fr perf"),
        "Le chien a vu la maison."
    );
    assert_eq!(
        pres_perf.realize(&en, &es, &[]).expect("en->es perf"),
        "El perro ha visto la casa."
    );
    assert_eq!(
        pres_perf.realize(&en, &ru, &[]).expect("en->ru perf"),
        "Собака увидела дом."
    );
    assert!(
        pres_perf.realize(&en, &az, &[]).is_err(),
        "target without perfect aspect must refuse instead of silently flattening"
    );

    // 2. Negated present perfect across all 5 languages.
    let neg_perf =
        SentenceAnalysis::read("The dog has not seen the house.", &en).expect("reads en neg perf");
    assert_eq!(
        neg_perf.realize(&en, &de, &[]).expect("en->de neg perf"),
        "Der Hund hat das Haus nicht gesehen."
    );
    assert_eq!(
        neg_perf.realize(&en, &fr, &[]).expect("en->fr neg perf"),
        "Le chien n'a pas vu la maison."
    );
    assert_eq!(
        neg_perf.realize(&en, &es, &[]).expect("en->es neg perf"),
        "El perro no ha visto la casa."
    );
    assert_eq!(
        neg_perf.realize(&en, &ru, &[]).expect("en->ru neg perf"),
        "Собака не увидела дом."
    );

    // 3. Synthetic Russian perfective past lowers into analytic perfect across
    //    EN, DE, FR, ES while imperfective Russian past stays simple past.
    let ru_perf = SentenceAnalysis::read("Собака увидела дом.", &ru).expect("reads ru perf");
    assert_eq!(
        ru_perf.realize(&ru, &en, &[]).expect("ru->en perf"),
        "Dog has seen house."
    );
    assert_eq!(
        ru_perf.realize(&ru, &de, &[]).expect("ru->de perf"),
        "Hund hat Haus gesehen."
    );
    assert_eq!(
        ru_perf.realize(&ru, &fr, &[]).expect("ru->fr perf"),
        "Chien a vu maison."
    );
    assert_eq!(
        ru_perf.realize(&ru, &es, &[]).expect("ru->es perf"),
        "Perro ha visto casa."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видела дом.", &ru)
            .expect("reads ru impf past")
            .realize(&ru, &en, &[])
            .expect("ru->en impf past"),
        "Dog saw house."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака не увидела дом.", &ru)
            .expect("reads ru neg perf")
            .realize(&ru, &en, &[])
            .expect("ru->en neg perf"),
        "Dog has not seen house."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака не увидела дом.", &ru)
            .expect("reads ru neg perf")
            .realize(&ru, &fr, &[])
            .expect("ru->fr neg perf"),
        "Chien n'a pas vu maison."
    );
    let ru_read = SentenceAnalysis::read("Ребёнок прочитал книгу.", &ru).expect("reads ru read");
    assert_eq!(
        ru_read.realize(&ru, &en, &[]).expect("ru->en read perf"),
        "Child has read book."
    );
    assert_eq!(
        ru_read.realize(&ru, &de, &[]).expect("ru->de read perf"),
        "Kind hat Buch gelesen."
    );
    assert_eq!(
        ru_read.realize(&ru, &fr, &[]).expect("ru->fr read perf"),
        "Enfant a lu livre."
    );
    assert_eq!(
        ru_read.realize(&ru, &es, &[]).expect("ru->es read perf"),
        "Niño ha leído libro."
    );

    // 4. Reverse from DE/FR/ES analytic perfect -> EN & RU.
    assert_eq!(
        SentenceAnalysis::read("Der Hund hat das Haus gesehen.", &de)
            .expect("reads de perf")
            .realize(&de, &en, &[])
            .expect("de->en perf"),
        "The dog has seen the house."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund hat das Haus gesehen.", &de)
            .expect("reads de perf")
            .realize(&de, &ru, &[])
            .expect("de->ru perf"),
        "Собака увидела дом."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien n'a pas vu la maison.", &fr)
            .expect("reads fr neg perf")
            .realize(&fr, &en, &[])
            .expect("fr->en neg perf"),
        "The dog has not seen the house."
    );
    assert_eq!(
        SentenceAnalysis::read("El perro ha visto la casa.", &es)
            .expect("reads es perf")
            .realize(&es, &ru, &[])
            .expect("es->ru perf"),
        "Собака увидела дом."
    );

    // 5. Pluperfect (`had`/`hatte`/`avait`/`había`) stays distinct from present
    //    perfect and honestly refuses in Russian (which has no distinct pluperfect).
    let pluperf =
        SentenceAnalysis::read("The dog had seen the house.", &en).expect("reads en pluperf");
    assert_eq!(
        pluperf.realize(&en, &de, &[]).expect("en->de pluperf"),
        "Der Hund hatte das Haus gesehen."
    );
    assert_eq!(
        pluperf.realize(&en, &fr, &[]).expect("en->fr pluperf"),
        "Le chien avait vu la maison."
    );
    assert_eq!(
        pluperf.realize(&en, &es, &[]).expect("en->es pluperf"),
        "El perro había visto la casa."
    );
    assert!(
        pluperf.realize(&en, &ru, &[]).is_err(),
        "pluperfect must not silently flatten into Russian simple perfective past"
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund hatte das Haus gesehen.", &de)
            .expect("reads de pluperf")
            .realize(&de, &en, &[])
            .expect("de->en pluperf"),
        "The dog had seen the house."
    );
}

#[test]
fn synthetic_and_analytic_superlatives_cross_translate_honestly() {
    let en = tag("en");
    let de = tag("de");
    let ru = tag("ru");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let az = tag("az");

    // 1. One English attributive superlative lowers across synthetic (DE) and
    //    analytic (RU agreeing `самый`, FR `la plus`, ES `más`, EO `plej`).
    let sup = SentenceAnalysis::read("The dog sees the biggest house.", &en)
        .expect("reads en superlative");
    assert_eq!(
        sup.realize(&en, &de, &[]).expect("en->de sup"),
        "Der Hund sieht das größte Haus."
    );
    assert_eq!(
        sup.realize(&en, &ru, &[]).expect("en->ru sup"),
        "Собака видит самый большой дом."
    );
    assert_eq!(
        sup.realize(&en, &fr, &[]).expect("en->fr sup"),
        "Le chien voit la maison la plus grande."
    );
    assert_eq!(
        sup.realize(&en, &es, &[]).expect("en->es sup"),
        "El perro ve la casa más grande."
    );
    assert_eq!(
        sup.realize(&en, &eo, &[]).expect("en->eo sup"),
        "La hundo vidas la plej grandan domon."
    );
    assert!(
        sup.realize(&en, &az, &[]).is_err(),
        "target without superlative must refuse instead of dropping Degree=Sup"
    );

    // 2. Russian agreeing `самый` across feminine, animate masculine, plural,
    //    and predicative superlatives.
    assert_eq!(
        SentenceAnalysis::read("The dog sees the biggest book.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru fem acc sup"),
        "Собака видит самую большую книгу."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the biggest child.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru masc anim acc sup"),
        "Собака видит самого большого ребёнка."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the biggest houses.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru plur acc sup"),
        "Собака видит самые большие дома."
    );
    let pred_sup =
        SentenceAnalysis::read("The house is biggest.", &en).expect("reads pred superlative");
    assert_eq!(
        pred_sup.realize(&en, &ru, &[]).expect("en->ru pred sup"),
        "Дом самый большой."
    );
    assert_eq!(
        pred_sup.realize(&en, &eo, &[]).expect("en->eo pred sup"),
        "La domo estas plej granda."
    );
    assert!(
        pred_sup.realize(&en, &de, &[]).is_err(),
        "German bare predicative superlative requires `am größten` and must refuse"
    );

    // 3. Reverse from DE, RU, FR, EO superlatives.
    let de_sup = SentenceAnalysis::read("Der Hund sieht das größte Haus.", &de)
        .expect("reads de superlative");
    assert_eq!(
        de_sup.realize(&de, &en, &[]).expect("de->en sup"),
        "The dog sees the biggest house."
    );
    assert_eq!(
        de_sup.realize(&de, &ru, &[]).expect("de->ru sup"),
        "Собака видит самый большой дом."
    );
    assert_eq!(
        de_sup.realize(&de, &fr, &[]).expect("de->fr sup"),
        "Le chien voit la maison la plus grande."
    );
    assert_eq!(
        de_sup.realize(&de, &es, &[]).expect("de->es sup"),
        "El perro ve la casa más grande."
    );
    assert_eq!(
        de_sup.realize(&de, &eo, &[]).expect("de->eo sup"),
        "La hundo vidas la plej grandan domon."
    );

    let ru_sup = SentenceAnalysis::read("Собака видит самый большой дом.", &ru)
        .expect("reads ru superlative");
    assert_eq!(
        ru_sup.realize(&ru, &en, &[]).expect("ru->en sup"),
        "Dog sees biggest house."
    );
    assert_eq!(
        ru_sup.realize(&ru, &de, &[]).expect("ru->de sup"),
        "Hund sieht größtes Haus."
    );
    assert_eq!(
        ru_sup.realize(&ru, &eo, &[]).expect("ru->eo sup"),
        "Hundo vidas plej grandan domon."
    );
    assert_eq!(
        SentenceAnalysis::read("Дом самый большой.", &ru)
            .expect("reads ru pred sup")
            .realize(&ru, &en, &[])
            .expect("ru->en pred sup"),
        "House is biggest."
    );

    let fr_sup = SentenceAnalysis::read("Le chien voit la maison la plus grande.", &fr)
        .expect("reads fr repeated-article superlative");
    assert_eq!(
        fr_sup.realize(&fr, &en, &[]).expect("fr->en sup"),
        "The dog sees the biggest house."
    );
    assert_eq!(
        fr_sup.realize(&fr, &de, &[]).expect("fr->de sup"),
        "Der Hund sieht das größte Haus."
    );
    assert_eq!(
        fr_sup.realize(&fr, &ru, &[]).expect("fr->ru sup"),
        "Собака видит самый большой дом."
    );

    let eo_sup = SentenceAnalysis::read("La hundo vidas la plej grandan domon.", &eo)
        .expect("reads eo superlative");
    assert_eq!(
        eo_sup.realize(&eo, &en, &[]).expect("eo->en sup"),
        "The dog sees the biggest house."
    );
    assert_eq!(
        eo_sup.realize(&eo, &de, &[]).expect("eo->de sup"),
        "Der Hund sieht das größte Haus."
    );
    assert_eq!(
        eo_sup.realize(&eo, &ru, &[]).expect("eo->ru sup"),
        "Собака видит самый большой дом."
    );
}

#[test]
fn wave7_world_languages_bring_builtin_profiles_to_70() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 70,
        "expected at least 70 built-in languages"
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Gujarati (gu) — 3-gender SOV, fused negative copula `નથી`, synthetic future.
        ("gu", "The house is big.", "ઘર મોટું છે.", "House is big."),
        (
            "gu",
            "The house is not big.",
            "ઘર મોટું નથી.",
            "House is not big.",
        ),
        (
            "gu",
            "The dog will see the house.",
            "કૂતરો ઘર જોશે.",
            "Dog will see house.",
        ),
        // Punjabi (pa) — Gurmukhi SOV ending in danda `।`, pre-copular negation `ਨਹੀਂ`.
        ("pa", "The house is big.", "ਘਰ ਵੱਡਾ ਹੈ।", "House is big."),
        (
            "pa",
            "The house is not big.",
            "ਘਰ ਵੱਡਾ ਨਹੀਂ ਹੈ।",
            "House is not big.",
        ),
        (
            "pa",
            "The dog will see the house.",
            "ਕੁੱਤਾ ਘਰ ਦੇਖੇਗਾ।",
            "Dog will see house.",
        ),
        // Malayalam (ml) — Dravidian SOV, accusative `-നെ`, fused negative copula `അല്ല`.
        ("ml", "The house is big.", "വീട് വലുത് ആണ്.", "House is big."),
        (
            "ml",
            "The house is not big.",
            "വീട് വലുത് അല്ല.",
            "House is not big.",
        ),
        (
            "ml",
            "The dog sees the house.",
            "നായ വീടിനെ കാണുന്നു.",
            "Dog sees house.",
        ),
        (
            "ml",
            "The dog saw the house.",
            "നായ വീടിനെ കണ്ടു.",
            "Dog saw house.",
        ),
        // Kannada (kn) — Dravidian SOV, accusative `-ಅನ್ನು`, fused negative copula `ಅಲ್ಲ`.
        ("kn", "The house is big.", "ಮನೆ ದೊಡ್ಡದು ಇದೆ.", "House is big."),
        (
            "kn",
            "The house is not big.",
            "ಮನೆ ದೊಡ್ಡದು ಅಲ್ಲ.",
            "House is not big.",
        ),
        (
            "kn",
            "The dog sees the house.",
            "ನಾಯಿ ಮನೆಯನ್ನು ನೋಡುತ್ತದೆ.",
            "Dog sees house.",
        ),
        // Nepali (ne) — Devanagari SOV ending in `।`, split-ergative `-ले` in past transitive.
        ("ne", "The house is big.", "घर ठूलो छ।", "House is big."),
        (
            "ne",
            "The house is not big.",
            "घर ठूलो छैन।",
            "House is not big.",
        ),
        (
            "ne",
            "The dog sees the house.",
            "कुकुर घर देख्छ।",
            "Dog sees house.",
        ),
        (
            "ne",
            "The dog saw the house.",
            "कुकुरले घर देख्यो।",
            "Dog saw house.",
        ),
        // Sinhala (si) — Insular Indo-Aryan SOV, non-agreeing synthetic present/past verbs.
        ("si", "The house is big.", "ගෙදර ලොකු වේ.", "House is big."),
        (
            "si",
            "The dog sees the house.",
            "බල්ලා ගෙදර දකිනවා.",
            "Dog sees house.",
        ),
        (
            "si",
            "The dog saw the house.",
            "බල්ලා ගෙදර දැක්කා.",
            "Dog saw house.",
        ),
        // Burmese (my) — Sino-Tibetan unspaced SOV ending in `။`.
        ("my", "The house is big.", "အိမ်ကြီးတယ်။", "House is big."),
        (
            "my",
            "The dog sees the house.",
            "ခွေးအိမ်မြင်တယ်။",
            "Dog sees house.",
        ),
        (
            "my",
            "The child reads the book.",
            "ကလေးစာအုပ်ဖတ်တယ်။",
            "Child reads book.",
        ),
        // Khmer (km) — Austroasiatic analytic unspaced SVO ending in `។`.
        ("km", "The house is big.", "ផ្ទះធំ។", "House is big."),
        (
            "km",
            "The dog will see the house.",
            "ឆ្កែនឹងឃើញផ្ទះ។",
            "Dog will see house.",
        ),
        (
            "km",
            "The child can read the book.",
            "ក្មេងអាចអានសៀវភៅ។",
            "Child can read book.",
        ),
        // Lao (lo) — Kra-Dai analytic unspaced SVO with bare predicates & `ບໍ່`/`ຈະ`.
        ("lo", "The house is big.", "ເຮືອນໃຫຍ່.", "House is big."),
        (
            "lo",
            "The house is not big.",
            "ເຮືອນບໍ່ໃຫຍ່.",
            "House is not big.",
        ),
        (
            "lo",
            "The dog will see the house.",
            "ໝາຈະເຫັນເຮືອນ.",
            "Dog will see house.",
        ),
        // Hausa (ha) — Chadic SVO with clause-final gender-agreeing copula `ne` & future `zai`.
        ("ha", "The house is big.", "Gida babba ne.", "House is big."),
        (
            "ha",
            "The dog will see the house.",
            "Kare zai ga gida.",
            "Dog will see house.",
        ),
        (
            "ha",
            "The child will read the book.",
            "Yaro zai karanta littafi.",
            "Child will read book.",
        ),
    ];

    for &(code, english_in, target_expected, english_back) in cases {
        let lang = tag(code);
        let forward = SentenceAnalysis::read(english_in, &en)
            .unwrap_or_else(|e| panic!("failed to read {english_in:?}: {e}"))
            .realize(&en, &lang, &[])
            .unwrap_or_else(|e| panic!("failed en -> {code} on {english_in:?}: {e}"));
        assert_eq!(forward, target_expected, "en -> {code} on {english_in:?}");

        let reverse = SentenceAnalysis::read(target_expected, &lang)
            .unwrap_or_else(|e| panic!("failed to read {code} {target_expected:?}: {e}"))
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("failed {code} -> en on {target_expected:?}: {e}"));
        assert_eq!(reverse, english_back, "{code} -> en on {target_expected:?}");
    }

    // Devanagari 3-way detection across Hindi, Marathi, and Nepali, plus unique-script
    // and Hausa lexical detection via the full 70-language `PackStore::with_builtins()`.
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("घर बड़ा है।", "hi"),
        ("घर मोठे आहे.", "mr"),
        ("घर ठूलो छ।", "ne"),
        ("ઘર મોટું છે.", "gu"),
        ("ਘਰ ਵੱਡਾ ਹੈ।", "pa"),
        ("വീട് വലുത് ആണ്.", "ml"),
        ("ಮನೆ ದೊಡ್ಡದು ಇದೆ.", "kn"),
        ("ගෙදර ලොකු වේ.", "si"),
        ("အိမ်ကြီးတယ်။", "my"),
        ("ផ្ទះធំ។", "km"),
        ("ເຮືອນໃຫຍ່.", "lo"),
        ("Gida babba ne.", "ha"),
    ] {
        let detected = store
            .detect_language(sample)
            .unwrap_or_else(|| panic!("expected detection for {sample:?} ({expected})"));
        assert_eq!(
            detected.as_str(),
            expected,
            "wrong detection for {sample:?}"
        );
    }
}

#[test]
fn review_fixes_romance_superlatives_chained_hops_same_lang_perfect_and_ja_completives() {
    let en = tag("en");
    let fr = tag("fr");
    let es = tag("es");
    let ja = tag("ja");
    let ru = tag("ru");

    // 1. French superlative same-language round-trip (`fr -> fr`) succeeds.
    assert_eq!(
        SentenceAnalysis::read("Le chien voit la maison la plus grande.", &fr)
            .expect("reads French superlative")
            .realize(&fr, &fr, &[])
            .expect("fr->fr superlative round-trip"),
        "Le chien voit la maison la plus grande."
    );

    // 2. Spanish definite `la casa más grande` without an explicit `que` standard
    //    is genuinely ambiguous between comparative ("the bigger house") and
    //    superlative ("the biggest house"): preserve `Degree=Cmp,Sup` for `es -> es`
    //    round-trips and refuse honestly when crossing into targets that must choose,
    //    while explicit standards (`que el libro`) and indefinites (`una casa más grande`)
    //    disambiguate cleanly as comparative — and heavy comparative phrases follow
    //    the head noun in English (`the house bigger than the book`).
    let es_ambig =
        SentenceAnalysis::read("El perro ve la casa más grande.", &es).expect("reads Spanish más");
    assert_eq!(
        es_ambig.realize(&es, &es, &[]).expect("es->es round-trip"),
        "El perro ve la casa más grande."
    );
    assert!(
        es_ambig.realize(&es, &en, &[]).is_err(),
        "ambiguous Spanish `la casa más grande` must not guess comparative vs superlative in English"
    );
    assert!(
        es_ambig.realize(&es, &ru, &[]).is_err(),
        "ambiguous Spanish `la casa más grande` must not guess comparative vs superlative in Russian"
    );
    assert_eq!(
        SentenceAnalysis::read("El perro ve una casa más grande.", &es)
            .expect("reads Spanish indefinite comparative")
            .realize(&es, &en, &[])
            .expect("es->en indefinite comparative"),
        "The dog sees a bigger house."
    );
    let es_heavy_cmp = SentenceAnalysis::read("El perro ve la casa más grande que el libro.", &es)
        .expect("reads Spanish comparative with explicit standard");
    assert_eq!(
        es_heavy_cmp
            .realize(&es, &en, &[])
            .expect("es->en heavy comparative"),
        "The dog sees the house bigger than the book."
    );
    assert_eq!(
        es_heavy_cmp
            .realize(&es, &ru, &[])
            .expect("es->ru heavy comparative"),
        "Собака видит дом больше книги."
    );

    // 3. French & Spanish perfect same-language round-trips (`fr -> fr`, `es -> es`)
    //    keep the active invariant participle reading cleanly, AND French active
    //    object-agreeing past participles (`que le chien a vue`) preserve Gender/Number.
    assert_eq!(
        SentenceAnalysis::read("El perro ha visto la casa.", &es)
            .expect("reads Spanish perfect")
            .realize(&es, &es, &[])
            .expect("es->es perfect round-trip"),
        "El perro ha visto la casa."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien a vu la maison.", &fr)
            .expect("reads French perfect")
            .realize(&fr, &fr, &[])
            .expect("fr->fr perfect round-trip"),
        "Le chien a vu la maison."
    );
    let fr_rel_perf = SentenceAnalysis::read("Le chien voit la maison que le chien a vue.", &fr)
        .expect("reads French relative clause with agreeing active participle vue");
    let vue_word = fr_rel_perf
        .analysis
        .words
        .iter()
        .find(|w| w.form == "vue")
        .expect("vue word present");
    assert!(
        vue_word
            .features
            .iter()
            .any(|f| f.name.as_str() == "Gender" && f.values.iter().any(|v| v.as_str() == "Fem"))
            && vue_word.features.iter().any(|f| {
                f.name.as_str() == "Number" && f.values.iter().any(|v| v.as_str() == "Sing")
            }),
        "French `que le chien a vue` must preserve Gender=Fem and Number=Sing on `vue`: {:?}",
        vue_word.features
    );
    assert_eq!(
        fr_rel_perf
            .realize(&fr, &fr, &[])
            .expect("fr->fr relative perfect round-trip"),
        "Le chien voit la maison que le chien a vue."
    );

    // 4. Chained hops (`en -> es -> en` and `en -> fr -> en` via `Translator::translate`
    //    with NO intervening reparse) preserve `Degree=Sup` (`biggest`, not `bigger`).
    let mut en_es_catalog = uast_natural_language::Catalog::seed_english();
    en_es_catalog
        .lexicon
        .extend(uast_natural_language::Catalog::seed_spanish().lexicon);
    en_es_catalog
        .lexicon
        .extend(uast_natural_language::Catalog::seed_french().lexicon);
    let translator = uast_natural_language::Translator::new()
        .in_profile(&en, LanguageProfile::english())
        .in_profile(&es, LanguageProfile::spanish())
        .in_profile(&fr, LanguageProfile::french())
        .with_lexicon(&en_es_catalog);

    let en_tree = uast_natural_language::Chunker::new(
        &uast_natural_language::Catalog::seed_english(),
        &LanguageProfile::english(),
    )
    .analyse("The dog sees the biggest house.", &en)
    .expect("analyses en superlative");

    let es_tree = translator
        .translate(&en_tree, &en, &es)
        .expect("en->es superlative tree");
    let back_from_es = translator
        .realize(
            &uast_natural_language::Catalog::seed_english(),
            &es_tree,
            &es,
            &en,
        )
        .expect("chained es->en superlative");
    assert_eq!(back_from_es.text, "The dog sees the biggest house.");

    let fr_tree = translator
        .translate(&en_tree, &en, &fr)
        .expect("en->fr superlative tree");
    let back_from_fr = translator
        .realize(
            &uast_natural_language::Catalog::seed_english(),
            &fr_tree,
            &fr,
            &en,
        )
        .expect("chained fr->en superlative");
    assert_eq!(back_from_fr.text, "The dog sees the biggest house.");

    // 5. Japanese nonpast completive (`子供は本を読んじゃう。`, `Aspect=Perf, Tense=Pres`)
    //    must NOT be shifted into English past-completed present perfect (`has read`)
    //    and must NOT silently drop completive aspect into plain present in Esperanto.
    let eo = tag("eo");
    let ja_completive = SentenceAnalysis::read("子供は本を読んじゃう。", &ja)
        .expect("reads Japanese nonpast completive");
    assert!(
        ja_completive.realize(&ja, &en, &[]).is_err(),
        "Japanese nonpast completive must refuse rather than shifting to English past perfect or dropping completion"
    );
    assert!(
        ja_completive.realize(&ja, &eo, &[]).is_err(),
        "Japanese nonpast completive must refuse rather than silently dropping completion in Esperanto"
    );
}
