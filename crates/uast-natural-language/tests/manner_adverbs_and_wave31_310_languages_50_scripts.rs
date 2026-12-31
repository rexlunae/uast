use std::collections::HashSet;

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
fn manner_and_temporal_adverbs_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English manner-adverb analysis lowers to all 7 languages with authentic
    //    per-language placement (EN/DE/FR/ES/EO post-object, RU pre-verbal, JA pre-verbal).
    let en_quickly = SentenceAnalysis::read("The child reads the book quickly.", &en)
        .expect("reads English quickly");
    assert_eq!(
        en_quickly.realize(&en, &ru, &[]).expect("en->ru quickly"),
        "Ребёнок быстро читает книгу."
    );
    assert_eq!(
        en_quickly.realize(&en, &de, &[]).expect("en->de quickly"),
        "Schnell liest das Kind das Buch."
    );
    assert_eq!(
        en_quickly.realize(&en, &fr, &[]).expect("en->fr quickly"),
        "L'enfant lit le livre vite."
    );
    assert_eq!(
        en_quickly.realize(&en, &es, &[]).expect("en->es quickly"),
        "El niño lee el libro rápidamente."
    );
    assert_eq!(
        en_quickly.realize(&en, &eo, &[]).expect("en->eo quickly"),
        "La infano legas la libron rapide."
    );
    assert_eq!(
        en_quickly.realize(&en, &ja, &[]).expect("en->ja quickly"),
        "子供が本を速く読む。"
    );

    // 2. One Russian pre-verbal `тихо` analysis lowers across all 7 languages (including
    //    Japanese `そっと`).
    let ru_quietly =
        SentenceAnalysis::read("Ребёнок тихо читает книгу.", &ru).expect("reads Russian тихо");
    assert_eq!(
        ru_quietly.realize(&ru, &en, &[]).expect("ru->en quietly"),
        "Child reads book quietly."
    );
    assert_eq!(
        ru_quietly.realize(&ru, &de, &[]).expect("ru->de quietly"),
        "Leise liest Kind Buch."
    );
    assert_eq!(
        ru_quietly.realize(&ru, &fr, &[]).expect("ru->fr quietly"),
        "Enfant lit livre doucement."
    );
    assert_eq!(
        ru_quietly.realize(&ru, &es, &[]).expect("ru->es quietly"),
        "Niño lee libro silenciosamente."
    );
    assert_eq!(
        ru_quietly.realize(&ru, &eo, &[]).expect("ru->eo quietly"),
        "Infano legas libron kviete."
    );
    assert_eq!(
        ru_quietly.realize(&ru, &ja, &[]).expect("ru->ja quietly"),
        "子供が本をそっと読む。"
    );

    // 3. One Japanese `そっと` analysis lowers cleanly into EN, RU, DE, FR, ES, EO.
    let ja_quietly =
        SentenceAnalysis::read("子供は本をそっと読む。", &ja).expect("reads Japanese そっと");
    assert_eq!(
        ja_quietly.realize(&ja, &en, &[]).expect("ja->en quietly"),
        "Child reads book quietly."
    );
    assert_eq!(
        ja_quietly.realize(&ja, &ru, &[]).expect("ja->ru quietly"),
        "Ребёнок тихо читает книгу."
    );
    assert_eq!(
        ja_quietly.realize(&ja, &de, &[]).expect("ja->de quietly"),
        "Leise liest Kind Buch."
    );
    assert_eq!(
        ja_quietly.realize(&ja, &fr, &[]).expect("ja->fr quietly"),
        "Enfant lit livre doucement."
    );

    // 4. Pre-verbal, post-verbal, subordinate, modal, and fronted V2 adverb positions.
    assert_eq!(
        translate_one("en", "ru", "The child always reads the book."),
        "Ребёнок всегда читает книгу."
    );
    assert_eq!(
        translate_one("es", "en", "El niño siempre lee el libro."),
        "The child reads the book always."
    );
    assert_eq!(
        translate_one("eo", "de", "La infano rapide legas la libron."),
        "Schnell liest das Kind das Buch."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок читает книгу медленно."),
        "Child reads book slowly."
    );
    assert_eq!(
        translate_one("en", "de", "The child wants to read the book quickly."),
        "Das Kind will das Buch schnell lesen."
    );
    assert_eq!(
        translate_one("de", "en", "Das Kind liest das Buch schnell."),
        "The child reads the book quickly."
    );
    assert_eq!(
        translate_one("de", "en", "Heute liest das Kind das Buch."),
        "The child reads the book today."
    );

    // 5. All remaining core manner & temporal concepts (`well`, `often`, `today`,
    //    `yesterday`, `tomorrow`, `now`) including French `aujourd'hui`.
    for (en_sent, ru_exp, de_exp, fr_exp, es_exp, eo_exp, ja_exp) in [
        (
            "The dog sees the house well.",
            "Собака хорошо видит дом.",
            "Gut sieht der Hund das Haus.",
            "Le chien voit la maison bien.",
            "El perro ve la casa bien.",
            "La hundo vidas la domon bone.",
            "犬が家をよく見る。",
        ),
        (
            "The dog sees the house often.",
            "Собака часто видит дом.",
            "Oft sieht der Hund das Haus.",
            "Le chien voit la maison souvent.",
            "El perro ve la casa frecuentemente.",
            "La hundo vidas la domon ofte.",
            "犬が家をしばしば見る。",
        ),
        (
            "The child reads the book today.",
            "Ребёнок сегодня читает книгу.",
            "Heute liest das Kind das Buch.",
            "L'enfant lit le livre aujourd'hui.",
            "El niño lee el libro hoy.",
            "La infano legas la libron hodiaŭ.",
            "子供が本を今日読む。",
        ),
        (
            "The child read the book yesterday.",
            "Ребёнок вчера читал книгу.",
            "Gestern las das Kind das Buch.",
            "L'enfant lisait le livre hier.",
            "El niño leyó el libro ayer.",
            "La infano legis la libron hieraŭ.",
            "子供が本を昨日読んだ。",
        ),
        (
            "The child reads the book now.",
            "Ребёнок сейчас читает книгу.",
            "Jetzt liest das Kind das Buch.",
            "L'enfant lit le livre maintenant.",
            "El niño lee el libro ahora.",
            "La infano legas la libron nun.",
            "子供が本を今読む。",
        ),
    ] {
        let parsed = SentenceAnalysis::read(en_sent, &en)
            .unwrap_or_else(|e| panic!("failed to read {en_sent:?}: {e}"));
        assert_eq!(parsed.realize(&en, &ru, &[]).expect("->ru"), ru_exp);
        assert_eq!(parsed.realize(&en, &de, &[]).expect("->de"), de_exp);
        assert_eq!(parsed.realize(&en, &fr, &[]).expect("->fr"), fr_exp);
        assert_eq!(parsed.realize(&en, &es, &[]).expect("->es"), es_exp);
        assert_eq!(parsed.realize(&en, &eo, &[]).expect("->eo"), eo_exp);
        assert_eq!(parsed.realize(&en, &ja, &[]).expect("->ja"), ja_exp);
    }
    assert_eq!(
        translate_one("fr", "en", "L'enfant lit le livre aujourd'hui."),
        "The child reads the book today."
    );
    assert_eq!(
        translate_one("fr", "en", "L'enfant lit le livre aujourd\u{2019}hui."),
        "The child reads the book today."
    );
    // Japanese `よく` is genuinely polysemous between manner (`well`) and
    // frequency (`often`): `子供はよく本を読む。` must not silently pick `well`,
    // whereas unambiguous `しばしば` translates cleanly as `often`.
    let ja_yoku = SentenceAnalysis::read("子供はよく本を読む。", &ja)
        .expect("parses Japanese polysemous よく clause");
    assert!(
        ja_yoku.realize(&ja, &en, &[]).is_err(),
        "ambiguous Japanese `よく` must refuse rather than silently picking manner `well`"
    );
    assert_eq!(
        translate_one("ja", "en", "子供はしばしば本を読む。"),
        "Child reads book often."
    );
    assert_eq!(
        translate_one("en", "ru", "The child will read the book tomorrow."),
        "Ребёнок завтра будет читать книгу."
    );
    assert_eq!(
        translate_one("en", "de", "The child will read the book tomorrow."),
        "Das Kind wird das Buch morgen lesen."
    );
    assert_eq!(
        translate_one("en", "eo", "The child will read the book tomorrow."),
        "La infano legos la libron morgaŭ."
    );
}

#[test]
fn wave31_ten_languages_reach_310_builtins_and_50_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 310,
        "expected at least 310 built-in languages after Wave 31, got {}",
        languages.len()
    );

    let catalog = Catalog::builtin();
    let scripts: HashSet<String> = languages
        .iter()
        .filter_map(|lang| {
            catalog.language(lang).and_then(|rec| {
                rec.scripts
                    .first()
                    .map(|s| s.system.code().as_str().to_string())
            })
        })
        .collect();
    assert!(
        scripts.len() >= 50,
        "expected at least 50 distinct world scripts across 310 built-ins, got {}",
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
        expected_script: WritingSystem,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "akk",
            cop_aff: "𒂍 𒃲.",
            cop_neg: "𒂍 𒌌 𒃲.",
            verb_see: "𒌨 𒂍 𒄿𒈥.",
            verb_read: "𒌉 𒁾 𒄿𒊭𒊍𒋛.",
            verb_neg_see: "𒌨 𒂍 𒌌 𒄿𒈥.",
            expected_script: WritingSystem::Cuneiform,
        },
        WaveCase {
            code: "egy",
            cop_aff: "𓉻 𓉐𓏤.",
            cop_neg: "𓂜 𓉻 𓉐𓏤.",
            verb_see: "𓌳𓁹 𓍿𓋴𓅓 𓉐𓏤.",
            verb_read: "𓈙𓂧 𓄡𓂋𓂧 𓏛𓏤.",
            verb_neg_see: "𓂜 𓌳𓁹 𓍿𓋴𓅓 𓉐𓏤.",
            expected_script: WritingSystem::EgyptianHieroglyphs,
        },
        WaveCase {
            code: "la",
            cop_aff: "Domus magna est.",
            cop_neg: "Domus non magna est.",
            verb_see: "Canis domum videt.",
            verb_read: "Puer librum legit.",
            verb_neg_see: "Canis domum non videt.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "sa",
            cop_aff: "गृहम् महत् अस्ति.",
            cop_neg: "गृहम् न महत् अस्ति.",
            verb_see: "श्वा गृहम् पश्यति.",
            verb_read: "बालकः पुस्तकम् पठति.",
            verb_neg_see: "श्वा गृहम् न पश्यति.",
            expected_script: WritingSystem::Devanagari,
        },
        WaveCase {
            code: "ang",
            cop_aff: "Hūs is micel.",
            cop_neg: "Hūs ne is micel.",
            verb_see: "Hund gesihþ hūs.",
            verb_read: "Cild rǣdeþ bōc.",
            verb_neg_see: "Hund ne gesihþ hūs.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "yua",
            cop_aff: "Nah nojoch.",
            cop_neg: "Nah maʼ nojoch.",
            verb_see: "Peekʼ ilik nah.",
            verb_read: "Paal xokik analteʼ.",
            verb_neg_see: "Peekʼ maʼ ilik nah.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "lkt",
            cop_aff: "Thípi tháŋka.",
            cop_neg: "Thípi tháŋka šni.",
            verb_see: "Šúŋka thípi waŋyáŋke.",
            verb_read: "Wakȟáŋyeža wówapi yawá.",
            verb_neg_see: "Šúŋka thípi waŋyáŋke šni.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "iba",
            cop_aff: "Bilik besai.",
            cop_neg: "Bilik enda besai.",
            verb_see: "Ukui meda bilik.",
            verb_read: "Nembiak macha bup.",
            verb_neg_see: "Ukui enda meda bilik.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "sco",
            cop_aff: "Hoose is muckle.",
            cop_neg: "Hoose is na muckle.",
            verb_see: "Dug sees hoose.",
            verb_read: "Bairn reids buik.",
            verb_neg_see: "Dug sees na hoose.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "dar",
            cop_aff: "Хъали халаси саби.",
            cop_neg: "Хъали халаси ахӏен.",
            verb_see: "Хя хъали чебиули.",
            verb_read: "Дурхӏя жуз бучӏули.",
            verb_neg_see: "Хя хъали чехӏебиули.",
            expected_script: WritingSystem::Cyrillic,
        },
    ];

    let en_cop_aff = SentenceAnalysis::read("The house is big.", &en).expect("en cop aff");
    let en_cop_neg = SentenceAnalysis::read("The house is not big.", &en).expect("en cop neg");
    let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
    let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
    let en_neg_see =
        SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");

    for case in cases {
        let lang = tag(case.code);
        assert!(
            LanguageProfile::for_language(&lang).is_some(),
            "missing profile for {}",
            case.code
        );
        let seed = Catalog::seed_for(&lang)
            .unwrap_or_else(|| panic!("missing seed catalog for {}", case.code));
        assert!(
            seed.language(&lang).is_some(),
            "seed for {} missing language record",
            case.code
        );
        let record = catalog
            .language(&lang)
            .unwrap_or_else(|| panic!("builtin catalog missing record for {}", case.code));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(&case.expected_script),
            "unexpected primary script for {}",
            case.code
        );

        assert_eq!(
            en_cop_aff.realize(&en, &lang, &[]).expect("en->cop aff"),
            case.cop_aff,
            "en -> {} cop_aff",
            case.code
        );
        assert_eq!(
            en_cop_neg.realize(&en, &lang, &[]).expect("en->cop neg"),
            case.cop_neg,
            "en -> {} cop_neg",
            case.code
        );
        assert_eq!(
            en_see.realize(&en, &lang, &[]).expect("en->see"),
            case.verb_see,
            "en -> {} verb_see",
            case.code
        );
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->read"),
            case.verb_read,
            "en -> {} verb_read",
            case.code
        );
        assert_eq!(
            en_neg_see.realize(&en, &lang, &[]).expect("en->neg see"),
            case.verb_neg_see,
            "en -> {} verb_neg_see",
            case.code
        );

        assert_eq!(
            translate_one(case.code, "en", case.cop_aff),
            "House is big.",
            "{} -> en cop_aff",
            case.code
        );
        assert_eq!(
            translate_one(case.code, "en", case.cop_neg),
            "House is not big.",
            "{} -> en cop_neg",
            case.code
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_see),
            "Dog sees house.",
            "{} -> en verb_see",
            case.code
        );
        if case.code != "la" {
            assert_eq!(
                translate_one(case.code, "en", case.verb_read),
                "Child reads book.",
                "{} -> en verb_read",
                case.code
            );
        }
        assert_eq!(
            translate_one(case.code, "en", case.verb_neg_see),
            "Dog does not see house.",
            "{} -> en verb_neg_see",
            case.code
        );

        let src_see = SentenceAnalysis::read(case.verb_see, &lang)
            .unwrap_or_else(|e| panic!("read({}, {:?}) failed: {e}", case.code, case.verb_see));
        assert_eq!(
            src_see.realize(&lang, &zh, &[]).expect("->zh"),
            "狗看房子。",
            "{} -> zh",
            case.code
        );

        assert_eq!(
            store.detect_language(case.verb_see),
            Some(lang.clone()),
            "auto-detection failed for {} ({:?})",
            case.code,
            case.verb_see
        );
    }

    // Shared-script uncertainty: the graded fit discounts Cuneiform and Egyptian
    // Hieroglyphs by their catalogue claimants (FF-2) and decides a script only a
    // single language claims.
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "𒀭𒀀𒁀 𒆠𒅔.";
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
    let sample = "𓀁𓀂𓀃 𓁀𓁁.";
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

    // Classical Latin & Classical Sanskrit gender AND singular/plural number
    // agreement (including verb agreement and honest refusal of unsupported
    // grammatical numbers rather than silently lowering plurals to singular).
    assert_eq!(
        translate_one("en", "la", "The dog is big."),
        "Canis magnus est."
    );
    assert_eq!(
        translate_one("la", "en", "Canis magnus est."),
        "Dog is big."
    );
    assert_eq!(
        translate_one("en", "la", "The dogs see the house."),
        "Canēs domum vident."
    );
    assert_eq!(
        translate_one("la", "en", "Canēs domum vident."),
        "Dogs see house."
    );
    assert_eq!(
        translate_one("en", "la", "The houses are big."),
        "Domūs magnae sunt."
    );
    assert_eq!(
        translate_one("la", "en", "Domūs magnae sunt."),
        "Houses are big."
    );
    // Distinguishable Latin present (`lĕgit`) vs perfect (`lēgit`) and plural
    // (`legunt`/`lēgērunt`); unmarked `legit` is genuinely tense-ambiguous and
    // must not silently pick present tense.
    assert_eq!(
        translate_one("en", "la", "The child read the book."),
        "Puer librum lēgit."
    );
    assert_eq!(
        translate_one("la", "en", "Puer librum lēgit."),
        "Child read book."
    );
    assert_eq!(
        translate_one("la", "en", "Puer librum lĕgit."),
        "Child reads book."
    );
    assert_eq!(
        translate_one("la", "en", "Puerī librum legunt."),
        "Children read book."
    );
    assert_eq!(
        translate_one("la", "ru", "Puerī librum lēgērunt."),
        "Дети читали книгу."
    );
    assert!(
        SentenceAnalysis::read("Puer librum legit.", &tag("la")).is_err(),
        "unmarked Latin `legit` is tense-ambiguous and must not silently pick present"
    );

    assert_eq!(
        translate_one("en", "sa", "The dog is big."),
        "श्वा महान् अस्ति."
    );
    assert_eq!(translate_one("sa", "en", "श्वा महान् अस्ति."), "Dog is big.");
    assert_eq!(
        translate_one("en", "sa", "The dogs see the house."),
        "श्वानः गृहम् पश्यन्ति."
    );
    assert_eq!(
        translate_one("sa", "en", "श्वानः गृहम् पश्यन्ति."),
        "Dogs see house."
    );
    assert_eq!(
        translate_one("en", "sa", "The child sees the dogs."),
        "बालकः शुनः पश्यति."
    );
    assert_eq!(
        translate_one("sa", "en", "बालकः शुनः पश्यति."),
        "Child sees dogs."
    );
    assert_eq!(
        translate_one("en", "sa", "The houses are big."),
        "गृहाणि महान्ति सन्ति."
    );
    assert_eq!(
        translate_one("sa", "en", "गृहाणि महान्ति सन्ति."),
        "Houses are big."
    );
    // Sanskrit Nom/Acc-syncretic neuter nouns (`पुस्तकम्`) are ambiguous when
    // standing alone before a transitive verb in a pro-drop clause, while overt
    // subject + neuter object (`बालकः पुस्तकम् पठति.`) parses cleanly with
    // `Case=Acc` on the object.
    assert!(
        SentenceAnalysis::read("पुस्तकम् पठति.", &tag("sa")).is_err(),
        "single neuter Sanskrit noun before transitive verb is ambiguous between subject and object"
    );
    assert_eq!(
        translate_one("sa", "en", "बालकः पुस्तकम् पठति."),
        "Child reads book."
    );
    // Rejecting an unsupported requested number (e.g. `Number=Dual` in Latin)
    // rather than silently dropping number and realizing singular `canis`.
    let mut dual_dog = SentenceAnalysis::read("The dog sees the house.", &en).expect("reads en");
    for word in &mut dual_dog.analysis.words {
        if word.lemma.as_deref() == Some("dog") {
            word.features
                .retain(|f| f.name != uast_core::FeatureName::NUMBER);
            word.features.push(uast_core::Feature::new(
                uast_core::FeatureName::NUMBER,
                uast_core::FeatureValue::DUAL,
            ));
        }
    }
    assert!(
        dual_dog.realize(&en, &tag("la"), &[]).is_err(),
        "Latin must reject unsupported Number=Dual instead of dropping it to singular"
    );
    // Accusative objects must not parse as nominal predicates in Latin or Sanskrit.
    assert!(
        SentenceAnalysis::read("Vir puerum.", &tag("la")).is_err(),
        "Latin accusative object must not parse as bare nominal predicate"
    );
    assert!(
        SentenceAnalysis::read("नरः बालकम्.", &tag("sa")).is_err(),
        "Sanskrit accusative object must not parse as bare nominal predicate"
    );
}
