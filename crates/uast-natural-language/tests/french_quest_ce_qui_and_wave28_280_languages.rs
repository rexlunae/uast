use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let from_tag = tag(from);
    let to_tag = tag(to);
    let analysis = SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|e| panic!("read({from}, {text:?}) failed: {e}"));
    analysis
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|e| panic!("realize({from}->{to}, {text:?}) failed: {e}"))
}

#[test]
fn french_quest_ce_qui_and_quest_ce_que_unify_six_language_what_questions() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Direct subject `what` lowers from one English analysis to all 6 targets,
    //    realizing French periphrastic `Qu'est-ce qui ...?`.
    let en_subj =
        SentenceAnalysis::read("What sees the house?", &en).expect("reads What sees the house?");
    assert_eq!(
        en_subj.realize(&en, &fr, &[]).expect("en->fr"),
        "Qu'est-ce qui voit la maison?"
    );
    assert_eq!(
        en_subj.realize(&en, &de, &[]).expect("en->de"),
        "Was sieht das Haus?"
    );
    assert_eq!(
        en_subj.realize(&en, &es, &[]).expect("en->es"),
        "Qué ve la casa?"
    );
    assert_eq!(
        en_subj.realize(&en, &eo, &[]).expect("en->eo"),
        "Kio vidas la domon?"
    );

    // 2. Copular & negated direct subject `what` in French (`Qu'est-ce qui est grand?`,
    //    `Qu'est-ce qui ne voit pas la maison?`).
    assert_eq!(
        translate_one("en", "fr", "What is big?"),
        "Qu'est-ce qui est grand?"
    );
    assert_eq!(
        translate_one("en", "fr", "What does not see the house?"),
        "Qu'est-ce qui ne voit pas la maison?"
    );
    assert_eq!(
        translate_one("de", "fr", "Was sieht das Haus?"),
        "Qu'est-ce qui voit la maison?"
    );
    assert_eq!(
        translate_one("es", "fr", "¿Qué es una casa?"),
        "Qu'est-ce qui est une maison?"
    );
    assert_eq!(
        translate_one("es", "fr", "¿Qué ve el perro?"),
        "Que voit le chien?"
    );
    assert_eq!(
        translate_one("eo", "fr", "Kio vidas la domon?"),
        "Qu'est-ce qui voit la maison?"
    );

    // 3. One French `Qu'est-ce qui ...?` analysis lowers to all 6 targets without reparsing.
    let fr_subj = SentenceAnalysis::read("Qu'est-ce qui voit la maison?", &fr)
        .expect("reads French Qu'est-ce qui voit la maison?");
    assert_eq!(
        fr_subj.realize(&fr, &en, &[]).expect("fr->en"),
        "What sees the house?"
    );
    assert_eq!(
        fr_subj.realize(&fr, &ru, &[]).expect("fr->ru"),
        "Что видит дом?"
    );
    assert_eq!(
        fr_subj.realize(&fr, &de, &[]).expect("fr->de"),
        "Was sieht das Haus?"
    );
    assert_eq!(
        fr_subj.realize(&fr, &es, &[]).expect("fr->es"),
        "Qué ve la casa?"
    );
    assert_eq!(
        fr_subj.realize(&fr, &eo, &[]).expect("fr->eo"),
        "Kio vidas la domon?"
    );
    assert_eq!(
        fr_subj.realize(&fr, &fr, &[]).expect("fr->fr"),
        "Qu'est-ce qui voit la maison?"
    );
    assert_eq!(
        translate_one("fr", "en", "Qu'est-ce qui est grand?"),
        "What is big?"
    );
    assert_eq!(
        translate_one("fr", "en", "Qu'est-ce qui ne voit pas la maison?"),
        "What does not see the house?"
    );

    // 4. Direct object `Qu'est-ce que ...?` and elided `Qu'est-ce qu'il ...?`
    //    parse in SVO order (no inversion) and lower cleanly across all 6 languages.
    let fr_obj = SentenceAnalysis::read("Qu'est-ce que le chien voit?", &fr)
        .expect("reads French Qu'est-ce que le chien voit?");
    assert_eq!(
        fr_obj.realize(&fr, &en, &[]).expect("fr->en obj"),
        "What does the dog see?"
    );
    assert_eq!(
        fr_obj.realize(&fr, &ru, &[]).expect("fr->ru obj"),
        "Что собака видит?"
    );
    assert_eq!(
        fr_obj.realize(&fr, &de, &[]).expect("fr->de obj"),
        "Was sieht der Hund?"
    );
    assert_eq!(
        fr_obj.realize(&fr, &es, &[]).expect("fr->es obj"),
        "Qué ve el perro?"
    );
    assert_eq!(
        fr_obj.realize(&fr, &eo, &[]).expect("fr->eo obj"),
        "Kion la hundo vidas?"
    );
    assert_eq!(
        fr_obj.realize(&fr, &fr, &[]).expect("fr->fr obj"),
        "Qu'est-ce que le chien voit?"
    );
    assert_eq!(
        translate_one("fr", "en", "Qu'est-ce qu'un enfant lit?"),
        "What does a child read?"
    );
    assert_eq!(
        translate_one("fr", "fr", "Qu'est-ce qu'un enfant lit?"),
        "Qu'est-ce qu'un enfant lit?"
    );
    assert_eq!(
        translate_one("fr", "en", "Qu'est-ce que le chien ne voit pas?"),
        "What does the dog not see?"
    );
    // Subject `Qu'est-ce qui` with preverbal object clitic (`me`), `xcomp` infinitive
    // (`Qu'est-ce que le chien veut voir?` stays SVO while bare `Que veut voir le chien?`
    // keeps inversion), and coordinated direct questions (`et qu'est-ce qui`).
    assert_eq!(
        translate_one("fr", "en", "Qu'est-ce qui me voit?"),
        "What sees me?"
    );
    assert_eq!(
        translate_one("fr", "fr", "Qu'est-ce qui me voit?"),
        "Qu'est-ce qui me voit?"
    );
    assert_eq!(translate_one("fr", "en", "Qui me voit?"), "Who sees me?");
    assert_eq!(translate_one("fr", "en", "Qui tu vois?"), "Who do you see?");
    assert_eq!(
        translate_one("fr", "en", "L'enfant sait qui le chien veut voir."),
        "The child knows who the dog wants to see."
    );
    // Long-distance extraction out of a finite `Ccomp` (`Qui tu sais que le chien voit?`)
    // must attach `qui` to the embedded verb `voit`, never to matrix `sais`, and refuse
    // when the embedded verb already has an explicit object.
    let long_dist = SentenceAnalysis::read("Qui tu sais que le chien voit?", &fr)
        .expect("reads long-distance French wh-object extraction");
    let qui_idx = long_dist
        .analysis
        .words
        .iter()
        .position(|w| w.form.eq_ignore_ascii_case("qui"))
        .expect("qui word");
    let voit_idx = long_dist
        .analysis
        .words
        .iter()
        .position(|w| w.form.eq_ignore_ascii_case("voit"))
        .expect("voit word");
    assert_eq!(
        long_dist.analysis.words[qui_idx].head,
        Some(voit_idx),
        "`qui` must attach to embedded `voit`, not matrix `sais`"
    );
    assert_eq!(
        long_dist.realize(&fr, &en, &[]).expect("fr->en long-dist"),
        "Who do you know that the dog sees?"
    );
    assert_eq!(
        long_dist.realize(&fr, &de, &[]).expect("fr->de long-dist"),
        "Wen weißt du, dass der Hund sieht?"
    );
    assert_eq!(
        long_dist.realize(&fr, &ru, &[]).expect("fr->ru long-dist"),
        "Кого ты знаешь, что собака видит?"
    );
    assert_eq!(
        long_dist.realize(&fr, &fr, &[]).expect("fr->fr long-dist"),
        "Qui tu sais que le chien voit?"
    );
    let long_dist_child = SentenceAnalysis::read("Qui l'enfant sait que le chien voit?", &fr)
        .expect("reads long-distance French wh-object extraction with nominal subject");
    assert_eq!(
        long_dist_child
            .realize(&fr, &en, &[])
            .expect("fr->en child long-dist"),
        "Who does the child know that the dog sees?"
    );
    assert_eq!(
        long_dist_child
            .realize(&fr, &eo, &[])
            .expect("fr->eo child long-dist"),
        "Kiun la infano scias ke la hundo vidas?"
    );
    // Genuine indirect questions inside matrix questions must keep the wh-word in the complement.
    assert_eq!(
        translate_one("en", "en", "Does the child know who the dog sees?"),
        "Does the child know who the dog sees?"
    );
    assert_eq!(
        translate_one("en", "de", "Does the child know who the dog sees?"),
        "Weiß das Kind, wen der Hund sieht?"
    );
    assert_eq!(
        translate_one("en", "ru", "Does the child know who the dog sees?"),
        "Ребёнок знает, кого собака видит?"
    );
    assert!(
        SentenceAnalysis::read("Qui tu sais que le chien voit la maison?", &fr).is_err(),
        "long-distance `qui` must refuse when embedded `voit` already has an explicit object"
    );
    assert!(
        SentenceAnalysis::read("Qui tu sais que le chien est vu?", &fr).is_err(),
        "long-distance `qui` must refuse when embedded passive `est vu` has no direct-object slot"
    );
    assert_eq!(
        translate_one("fr", "en", "Qu'est-ce que le chien veut voir?"),
        "What does the dog want to see?"
    );
    assert_eq!(
        translate_one("fr", "fr", "Qu'est-ce que le chien veut voir?"),
        "Qu'est-ce que le chien veut voir?"
    );
    assert_eq!(
        translate_one("en", "fr", "What does the dog want to see?"),
        "Que veut voir le chien?"
    );
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "Qu'est-ce qui voit la maison et qu'est-ce qui lit le livre?"
        ),
        "What sees the house and what reads the book?"
    );
    assert!(
        SentenceAnalysis::read(
            "Qu'est-ce qui voit la maison et qu'est-ce qui lit le livre.",
            &fr
        )
        .is_err(),
        "coordinated declarative with period must still refuse `qu'est-ce qui`"
    );
    assert!(
        SentenceAnalysis::read("Qu'est-ce qu'il lit?", &fr).is_ok(),
        "reads elided `Qu'est-ce qu'il lit?`"
    );

    // 5. Direct-quoted French subject `what` uses `qu'est-ce qui`, while indirect `Ccomp`
    //    stays `ce qui` / `ce que`.
    assert_eq!(
        translate_one("en", "fr", "The child asks \"what sees the house?\""),
        "L'enfant demande \"qu'est-ce qui voit la maison?\""
    );
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "L'enfant demande \"qu'est-ce qui voit la maison?\""
        ),
        "The child asks \"what sees the house?\""
    );
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "L'enfant demande \"qu'est-ce que le chien voit?\""
        ),
        "The child asks \"what does the dog see?\""
    );
    assert_eq!(
        translate_one("en", "fr", "The child knows what sees the house."),
        "L'enfant sait ce qui voit la maison."
    );

    // 6. Ungrammatical French `qu'est-ce` forms are refused honestly.
    assert!(
        SentenceAnalysis::read("Qu'est-ce qui voit la maison.", &fr).is_err(),
        "declarative period on `qu'est-ce qui` must be refused"
    );
    assert!(
        SentenceAnalysis::read("Qu'est-ce que voit le chien?", &fr).is_err(),
        "inverted `*Qu'est-ce que voit le chien?` must be refused"
    );
    assert!(
        SentenceAnalysis::read("L'enfant sait qu'est-ce qui voit la maison.", &fr).is_err(),
        "indirect `Ccomp` must use `ce qui`, not `*qu'est-ce qui`"
    );
}

#[test]
fn wave28_ten_languages_reach_280_builtins_and_44_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 280,
        "expected at least 280 built-in languages after Wave 28, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let catalog = Catalog::builtin();
    let store = PackStore::with_builtins();

    struct WaveCase {
        code: &'static str,
        cop_aff: &'static str,
        cop_neg: &'static str,
        verb_see: &'static str,
        verb_read: &'static str,
        verb_neg_see: &'static str,
        expected_script: WritingSystem,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "phn",
            cop_aff: "𐤁𐤕 𐤓𐤁.",
            cop_neg: "𐤁𐤕 𐤁𐤋 𐤓𐤁.",
            verb_see: "𐤊𐤋𐤁 𐤇𐤆 𐤁𐤕.",
            verb_read: "𐤉𐤋𐤃 𐤒𐤓𐤀 𐤎𐤐𐤓.",
            verb_neg_see: "𐤊𐤋𐤁 𐤁𐤋 𐤇𐤆 𐤁𐤕.",
            expected_script: WritingSystem::Phoenician,
        },
        WaveCase {
            code: "otk",
            cop_aff: "𐰋 𐰆𐰞𐰍.",
            cop_neg: "𐰋 𐰆𐰞𐰍 𐰼𐰢𐰔.",
            verb_see: "𐰃𐱅 𐰋𐰏 𐰚𐰇𐰼𐰇𐰼.",
            verb_read: "𐰆𐰍𐰞 𐰋𐱅𐰏𐰤 𐰆𐰴𐰃𐰺.",
            verb_neg_see: "𐰃𐱅 𐰋𐰏 𐰚𐰇𐰼𐰢𐰔.",
            expected_script: WritingSystem::OldTurkic,
        },
        WaveCase {
            code: "izh",
            cop_aff: "Koti on suur.",
            cop_neg: "Koti ei oo suur.",
            verb_see: "Koira näkköö koin.",
            verb_read: "Laps lukkoo kirjan.",
            verb_neg_see: "Koira ei näe koin.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "vot",
            cop_aff: "Riihi on suuri.",
            cop_neg: "Riihi eb õõ suuri.",
            verb_see: "Koira näeb riihee.",
            verb_read: "Lahsi lugõb tširjaa.",
            verb_neg_see: "Koira eb näe riihee.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "olo",
            cop_aff: "Taloi on suuri.",
            cop_neg: "Taloi ei ole suuri.",
            verb_see: "Koiru nägöy taloidu.",
            verb_read: "Lapsi lugou kniigua.",
            verb_neg_see: "Koiru ei näe taloidu.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "ket",
            cop_aff: "Ӄусь ӄа.",
            cop_neg: "Ӄусь бәнь ӄа.",
            verb_see: "Тиб ӄусь доӈ.",
            verb_read: "Дыл ӄинига датаӈ.",
            verb_neg_see: "Тиб ӄусь бәнь доӈ.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "esu",
            cop_aff: "Ena angtuq.",
            cop_neg: "Ena angtuunrituq.",
            verb_see: "Qimugta ena tangrraa.",
            verb_read: "Mikelnguq kalikaq naaqaa.",
            verb_neg_see: "Qimugta ena tangrrnritaa.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "ale",
            cop_aff: "Ulax̂ angunax̂.",
            cop_neg: "Ulax̂ angunalakax̂.",
            verb_see: "Sabaakax̂ ulax̂ ukux̂takux̂.",
            verb_read: "Usux̂ kiniigax̂ tugidakux̂.",
            verb_neg_see: "Sabaakax̂ ulax̂ ukux̂talakax̂.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "ckt",
            cop_aff: "Яраӈы нымейӈэӄин.",
            cop_neg: "Яраӈы эмейӈэкэ.",
            verb_see: "Ъыттъын яраӈы гэлъулин.",
            verb_read: "Ӈэнӄэй калеткокэли калеткоркын.",
            verb_neg_see: "Ъыттъын яраӈы элъукэ.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "niv",
            cop_aff: "Тыф пила.",
            cop_neg: "Тыф пилағәв.",
            verb_see: "Ӄанӈ тыф няӈдь.",
            verb_read: "Эғлаӈ питьғи утьдь.",
            verb_neg_see: "Ӄанӈ тыф няӈӄаукдь.",
            expected_script: WritingSystem::Cyrillic,
        },
    ];

    for &WaveCase {
        code,
        cop_aff,
        cop_neg,
        verb_see,
        verb_read,
        verb_neg_see,
        ref expected_script,
    } in cases
    {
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
        assert_eq!(
            translate_one("en", code, "The dog does not see the house."),
            verb_neg_see,
            "en -> {code} transitive negative see"
        );

        let neg_back = translate_one(code, "en", cop_neg);
        assert!(
            matches!(
                neg_back.as_str(),
                "The house is not big." | "House is not big."
            ),
            "{code} -> en copular negative round-trip was {neg_back:?}"
        );
        let neg_verb_back = translate_one(code, "en", verb_neg_see);
        assert!(
            matches!(
                neg_verb_back.as_str(),
                "The dog does not see the house." | "Dog does not see house."
            ),
            "{code} -> en verbal negative round-trip was {neg_verb_back:?}"
        );

        // One source analysis lowers to multiple targets (`en` and `zh`) without reparsing.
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
            .find(|r| r.code.as_str() == code)
            .unwrap_or_else(|| panic!("missing language record for {code}"));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(expected_script),
            "{code} writing system"
        );
    }

    // Phoenician (Phoenician/Punic/Paleo-Hebrew) and Old Turkic (Orkhon/Old Uyghur/Yenisei)
    // are shared historical scripts: the graded fit discounts each by its catalogue
    // claimants (FF-2) and decides only a script one language claims.
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "𐤀𐤍𐤊 𐤌𐤋𐤊.";
    let script = WritingSystem::of(sample.chars().next().expect("non-empty sample"))
        .expect("the sample's script");
    let claimants: Vec<_> = catalog
        .languages
        .iter()
        .filter(|language| language.scripts.iter().any(|s| s.system == script))
        .map(|language| language.code.clone())
        .collect();
    assert_eq!(
        store.detect_language(sample),
        (claimants.len() == 1).then(|| claimants[0].clone()),
        "graded detection of {script:?} text {sample:?}, claimants {claimants:?}"
    );
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "𐱅𐰭𐰼𐰃 𐱅𐰇𐰼𐰚.";
    let script = WritingSystem::of(sample.chars().next().expect("non-empty sample"))
        .expect("the sample's script");
    let claimants: Vec<_> = catalog
        .languages
        .iter()
        .filter(|language| language.scripts.iter().any(|s| s.system == script))
        .map(|language| language.code.clone())
        .collect();
    assert_eq!(
        store.detect_language(sample),
        (claimants.len() == 1).then(|| claimants[0].clone()),
        "graded detection of {script:?} text {sample:?}, claimants {claimants:?}"
    );

    // Old Turkic `𐰼𐰢𐰔` only negates nominal/adjectival predicates, never finite verbs.
    assert!(SentenceAnalysis::read("𐰃𐱅 𐰋𐰏 𐰚𐰇𐰼𐰇𐰼 𐰼𐰢𐰔.", &tag("otk")).is_err());

    // All 3 new Finnic languages handle past negative copular connegatives authentically
    // and expand synthetic negation (Khakas `кӧрбинче`) with their required negative auxiliary.
    assert_eq!(
        translate_one("en", "izh", "The house was not big."),
        "Koti ei ollt suur."
    );
    assert_eq!(
        translate_one("en", "vot", "The house was not big."),
        "Riihi eb õllu suuri."
    );
    assert_eq!(
        translate_one("en", "olo", "The house was not big."),
        "Taloi ei olluh suuri."
    );
    assert!(
        translate_one("kjh", "izh", "Адай ибні кӧрбинче.").contains(" ei "),
        "Khakas synthetic negative verb must expand Ingrian `ei`"
    );
    assert!(
        translate_one("kjh", "vot", "Адай ибні кӧрбинче.").contains(" eb "),
        "Khakas synthetic negative verb must expand Votic `eb`"
    );
    assert!(
        translate_one("kjh", "olo", "Адай ибні кӧрбинче.").contains(" ei "),
        "Khakas synthetic negative verb must expand Livvi `ei`"
    );

    // Bare nominal predicates round-trip across the new bare-predicate SOV languages.
    for &(code, nom_sent) in &[
        ("otk", "𐰼 𐰆𐰍𐰞."),
        ("ket", "Кеʼт дыл."),
        ("esu", "Angun mikelnguq."),
        ("ale", "Tayaĝux̂ usux̂."),
        ("ckt", "Ӄлявыл ӈэнӄэй."),
        ("niv", "Нивх эғлаӈ."),
    ] {
        assert_eq!(
            translate_one("en", code, "The man is a child."),
            nom_sent,
            "en -> {code} bare nominal predicate"
        );
        assert!(
            matches!(
                translate_one(code, "en", nom_sent).as_str(),
                "The man is a child." | "Man is child." | "The man is the child."
            ),
            "{code} -> en bare nominal round-trip failed for {nom_sent:?}"
        );
    }
}
