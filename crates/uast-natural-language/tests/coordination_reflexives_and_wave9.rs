//! Milestone 19 integration tests:
//! - Part A: Clause & NP coordination (`and`, `or`, `but`), compound subject
//!   agreement (additive plural & uniform-number disjunctive), coordinated NP
//!   case inheritance, and German V2 coordinated main clauses.
//! - Part B: Cross-lingual reflexive pronouns (`uast:self`, `Reflex=Yes`),
//!   Principle A/B binding, invariant Russian `себя`, Romance pre-verbal
//!   reflexive clitics (`se`/`me`/`nous`/`nos`), and honest natural-gender
//!   refusal when translating genderless `child` + `себя` into English.

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn coordination_compound_subjects_and_adversative_clauses_cross_translate() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Additive compound subject -> plural verb agreement across all 6 languages
    //    from ONE English analysis (without reparsing).
    let and_subj = SentenceAnalysis::read("The dog and the child see the house.", &en)
        .expect("reads compound subject");
    assert_eq!(
        and_subj.realize(&en, &ru, &[]).expect("en->ru compound"),
        "Собака и ребёнок видят дом."
    );
    assert_eq!(
        and_subj.realize(&en, &de, &[]).expect("en->de compound"),
        "Der Hund und das Kind sehen das Haus."
    );
    assert_eq!(
        and_subj.realize(&en, &fr, &[]).expect("en->fr compound"),
        "Le chien et l'enfant voient la maison."
    );
    assert_eq!(
        and_subj.realize(&en, &es, &[]).expect("en->es compound"),
        "El perro y el niño ven la casa."
    );
    assert_eq!(
        and_subj.realize(&en, &eo, &[]).expect("en->eo compound"),
        "La hundo kaj la infano vidas la domon."
    );

    // 2. Additive compound subject in copular clauses -> plural predicate agreement.
    let cop_and = SentenceAnalysis::read("The house and the book are big.", &en)
        .expect("reads copular compound subject");
    assert_eq!(
        cop_and.realize(&en, &ru, &[]).expect("en->ru cop compound"),
        "Дом и книга большие."
    );
    assert_eq!(
        cop_and.realize(&en, &de, &[]).expect("en->de cop compound"),
        "Das Haus und das Buch sind groß."
    );
    assert_eq!(
        cop_and.realize(&en, &fr, &[]).expect("en->fr cop compound"),
        "La maison et le livre sont grands."
    );
    assert_eq!(
        cop_and.realize(&en, &es, &[]).expect("en->es cop compound"),
        "La casa y el libro son grandes."
    );
    assert_eq!(
        cop_and.realize(&en, &eo, &[]).expect("en->eo cop compound"),
        "La domo kaj la libro estas grandaj."
    );
    assert_eq!(
        SentenceAnalysis::read("Дом и книга большие.", &ru)
            .expect("reads ru compound copular")
            .realize(&ru, &en, &[])
            .expect("ru->en compound copular"),
        "House and book are big."
    );

    // 3. Coordinated object case inheritance (`Собака видит дом и книгу.`,
    //    `Der Hund sieht das Haus und den Mann.`, `La hundo vidas la domon kaj la libron.`).
    let and_obj = SentenceAnalysis::read("The dog sees the house and the book.", &en)
        .expect("reads compound object");
    assert_eq!(
        and_obj.realize(&en, &ru, &[]).expect("en->ru compound obj"),
        "Собака видит дом и книгу."
    );
    assert_eq!(
        and_obj.realize(&en, &eo, &[]).expect("en->eo compound obj"),
        "La hundo vidas la domon kaj la libron."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видит дом и книгу.", &ru)
            .expect("reads ru compound acc obj")
            .realize(&ru, &en, &[])
            .expect("ru->en compound obj"),
        "Dog sees house and book."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house and the man.", &en)
            .unwrap()
            .realize(&en, &de, &[])
            .expect("en->de compound acc obj"),
        "Der Hund sieht das Haus und den Mann."
    );

    // 4. Disjunctive coordination (`or` / `или` / `oder` / `ou` / `o` / `aŭ`)
    //    with uniformly singular conjuncts preserves singular verb agreement.
    let or_subj = SentenceAnalysis::read("The dog or the child sees the house.", &en)
        .expect("reads disjunctive subject");
    assert_eq!(
        or_subj.realize(&en, &ru, &[]).expect("en->ru or"),
        "Собака или ребёнок видит дом."
    );
    assert_eq!(
        or_subj.realize(&en, &de, &[]).expect("en->de or"),
        "Der Hund oder das Kind sieht das Haus."
    );
    assert_eq!(
        or_subj.realize(&en, &fr, &[]).expect("en->fr or"),
        "Le chien ou l'enfant voit la maison."
    );
    assert_eq!(
        or_subj.realize(&en, &es, &[]).expect("en->es or"),
        "El perro o el niño ve la casa."
    );
    assert_eq!(
        or_subj.realize(&en, &eo, &[]).expect("en->eo or"),
        "La hundo aŭ la infano vidas la domon."
    );

    // 5. Adversative clause coordination (`but` / `но` / `aber` / `mais` / `pero` / `sed`),
    //    including German V2 main-clause order in the second conjunct.
    let but_clause = SentenceAnalysis::read("The house is big, but the book is not big.", &en)
        .expect("reads adversative clause");
    assert_eq!(
        but_clause.realize(&en, &ru, &[]).expect("en->ru but"),
        "Дом большой, но книга не большая."
    );
    assert_eq!(
        but_clause.realize(&en, &de, &[]).expect("en->de but"),
        "Das Haus ist groß, aber das Buch ist nicht groß."
    );
    assert_eq!(
        but_clause.realize(&en, &fr, &[]).expect("en->fr but"),
        "La maison est grande, mais le livre n'est pas grand."
    );
    assert_eq!(
        but_clause.realize(&en, &es, &[]).expect("en->es but"),
        "La casa es grande, pero el libro no es grande."
    );
    assert_eq!(
        but_clause.realize(&en, &eo, &[]).expect("en->eo but"),
        "La domo estas granda, sed la libro ne estas granda."
    );
    assert_eq!(
        SentenceAnalysis::read("Дом большой, но книга не большая.", &ru)
            .expect("reads ru adversative clause")
            .realize(&ru, &en, &[])
            .expect("ru->en adversative clause"),
        "House is big, but book is not big."
    );

    // 6. Agreement validation: reject singular verb with additive compound subject
    //    and reject finite plural/infinitive verb with uniformly singular disjunction,
    //    while accepting nearest-conjunct disjunctive agreement and coordinated clauses
    //    following direct objects (`The dog sees the house or the child reads the book.`).
    assert!(
        SentenceAnalysis::read("The dog and the child sees the house.", &en).is_err(),
        "additive compound subject must reject singular verb `sees`"
    );
    assert!(
        SentenceAnalysis::read("The dog or the child see the house.", &en).is_err(),
        "infinitive `see` must not mask finite singular agreement error on `The dog or the child`"
    );
    assert!(
        SentenceAnalysis::read("You or the dog sees the house.", &en).is_ok(),
        "disjunctive subject must allow nearest-conjunct agreement (`the dog sees`)"
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house or the child reads the book.", &en)
            .expect("reads coordinated clauses after direct object")
            .realize(&en, &ru, &[])
            .expect("en->ru coordinated clauses after direct object"),
        "Собака видит дом или ребёнок читает книгу."
    );
    // Cyclic `Conj` graph must return an error promptly instead of hanging.
    let mut cyclic = SentenceAnalysis::read("The dog and the child see the house.", &en).unwrap();
    let dog_idx = cyclic
        .analysis
        .words
        .iter()
        .position(|w| w.form.eq_ignore_ascii_case("dog"))
        .unwrap();
    let child_idx = cyclic
        .analysis
        .words
        .iter()
        .position(|w| w.form.eq_ignore_ascii_case("child"))
        .unwrap();
    cyclic.analysis.words[dog_idx].head = Some(child_idx);
    cyclic.analysis.words[dog_idx].relation = "conj".parse().unwrap();
    assert!(
        uast_natural_language::Realizer::new(&uast_natural_language::Catalog::seed_english())
            .realize(&cyclic.analysis, &en, &LanguageProfile::english())
            .is_err(),
        "cyclic Conj graph must return Err rather than hanging"
    );
}

#[test]
fn reflexive_pronouns_and_binding_cross_translate_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. 3rd-person singular neuter reflexive (`The dog sees itself.`) lowers across
    //    Russian invariant `себя`, German `sich`, French/Spanish pre-verbal `se`, EO `sin`.
    let dog_self =
        SentenceAnalysis::read("The dog sees itself.", &en).expect("reads en 3sg reflexive");
    assert_eq!(
        dog_self.realize(&en, &ru, &[]).expect("en->ru 3sg reflex"),
        "Собака видит себя."
    );
    assert_eq!(
        dog_self.realize(&en, &de, &[]).expect("en->de 3sg reflex"),
        "Der Hund sieht sich."
    );
    assert_eq!(
        dog_self.realize(&en, &fr, &[]).expect("en->fr 3sg reflex"),
        "Le chien se voit."
    );
    assert_eq!(
        dog_self.realize(&en, &es, &[]).expect("en->es 3sg reflex"),
        "El perro se ve."
    );
    assert_eq!(
        dog_self.realize(&en, &eo, &[]).expect("en->eo 3sg reflex"),
        "La hundo vidas sin."
    );

    // 2. 1st-person singular (`I see myself.`) and plural (`We see ourselves.`,
    //    `They see themselves.`) across all 6 languages.
    let i_self = SentenceAnalysis::read("I see myself.", &en).expect("reads 1sg reflexive");
    assert_eq!(
        i_self.realize(&en, &ru, &[]).expect("en->ru 1sg reflex"),
        "Я вижу себя."
    );
    assert_eq!(
        i_self.realize(&en, &de, &[]).expect("en->de 1sg reflex"),
        "Ich sehe mich."
    );
    assert_eq!(
        i_self.realize(&en, &fr, &[]).expect("en->fr 1sg reflex"),
        "Je me vois."
    );
    assert_eq!(
        i_self.realize(&en, &es, &[]).expect("en->es 1sg reflex"),
        "Yo me veo."
    );
    assert_eq!(
        i_self.realize(&en, &eo, &[]).expect("en->eo 1sg reflex"),
        "Mi vidas min."
    );

    let we_self = SentenceAnalysis::read("We see ourselves.", &en).expect("reads 1pl reflexive");
    assert_eq!(
        we_self.realize(&en, &ru, &[]).expect("en->ru 1pl reflex"),
        "Мы видим себя."
    );
    assert_eq!(
        we_self.realize(&en, &de, &[]).expect("en->de 1pl reflex"),
        "Wir sehen uns."
    );
    assert_eq!(
        we_self.realize(&en, &fr, &[]).expect("en->fr 1pl reflex"),
        "Nous nous voyons."
    );
    assert_eq!(
        we_self.realize(&en, &es, &[]).expect("en->es 1pl reflex"),
        "Nosotros nos vemos."
    );
    assert_eq!(
        we_self.realize(&en, &eo, &[]).expect("en->eo 1pl reflex"),
        "Ni vidas nin."
    );

    let they_self =
        SentenceAnalysis::read("They see themselves.", &en).expect("reads 3pl reflexive");
    assert_eq!(
        they_self.realize(&en, &ru, &[]).expect("en->ru 3pl reflex"),
        "Они видят себя."
    );
    assert_eq!(
        they_self.realize(&en, &de, &[]).expect("en->de 3pl reflex"),
        "Sie sehen sich."
    );
    assert_eq!(
        they_self.realize(&en, &fr, &[]).expect("en->fr 3pl reflex"),
        "Ils se voient."
    );
    assert_eq!(
        they_self.realize(&en, &es, &[]).expect("en->es 3pl reflex"),
        "Ellos se ven."
    );
    assert_eq!(
        they_self.realize(&en, &eo, &[]).expect("en->eo 3pl reflex"),
        "Ili vidas sin."
    );

    // 3. Reverse from Russian invariant `себя`, German `mich`/`sich`, French `se`/`me`,
    //    Spanish `se`/`me`, and Esperanto `sin`/`min` — including Principle B non-reflexive
    //    control (`Er sieht mich.` -> `He sees me.`, NOT reflexive!).
    assert_eq!(
        SentenceAnalysis::read("Собака видит себя.", &ru)
            .expect("reads ru собака себя")
            .realize(&ru, &en, &[])
            .expect("ru->en собака себя"),
        "Dog sees itself."
    );
    assert_eq!(
        SentenceAnalysis::read("Человек видит себя.", &ru)
            .expect("reads ru человек себя")
            .realize(&ru, &en, &[])
            .expect("ru->en человек себя"),
        "Man sees himself."
    );
    assert_eq!(
        SentenceAnalysis::read("Я вижу себя.", &ru)
            .expect("reads ru я себя")
            .realize(&ru, &en, &[])
            .expect("ru->en я себя"),
        "I see myself."
    );
    assert_eq!(
        SentenceAnalysis::read("Ich sehe mich.", &de)
            .expect("reads de bound mich")
            .realize(&de, &en, &[])
            .expect("de->en bound mich"),
        "I see myself."
    );
    assert_eq!(
        SentenceAnalysis::read("Ich sehe mich.", &de)
            .expect("reads de bound mich")
            .realize(&de, &ru, &[])
            .expect("de->ru bound mich"),
        "Я вижу себя."
    );
    assert_eq!(
        SentenceAnalysis::read("Er sieht mich.", &de)
            .expect("reads de non-reflexive mich")
            .realize(&de, &en, &[])
            .expect("de->en non-reflexive mich"),
        "He sees me."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien se voit.", &fr)
            .expect("reads fr se")
            .realize(&fr, &en, &[])
            .expect("fr->en se"),
        "The dog sees itself."
    );
    assert_eq!(
        SentenceAnalysis::read("El perro se ve.", &es)
            .expect("reads es se")
            .realize(&es, &ru, &[])
            .expect("es->ru se"),
        "Собака видит себя."
    );
    assert_eq!(
        SentenceAnalysis::read("Yo me veo.", &es)
            .expect("reads es bound me")
            .realize(&es, &en, &[])
            .expect("es->en bound me"),
        "I see myself."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog and I see ourselves.", &en)
            .expect("reads compound subject reflexive")
            .realize(&en, &ru, &[])
            .expect("en->ru compound subject reflexive"),
        "Собака и я видим себя."
    );
    assert_eq!(
        SentenceAnalysis::read("Weil ich mich sehe, ist das Haus groß.", &de)
            .expect("reads fronted German weil reflexive")
            .realize(&de, &en, &[])
            .expect("de->en fronted weil reflexive"),
        "The house is big because I see myself."
    );
    // Malagasy non-pro-drop declarative with a lone NP reads that NP as Nsubj, not Obj.
    let mg = tag("mg");
    let mg_lone =
        SentenceAnalysis::read("Mahita ny alika.", &mg).expect("reads Malagasy lone subject");
    assert!(
        mg_lone.analysis.words.iter().any(|w| {
            w.form == "alika" && w.relation.relation == uast_core::UniversalRelation::Nsubj
        }),
        "Malagasy lone NP `ny alika` must be Nsubj, not Obj: {:?}",
        mg_lone.analysis.words
    );
    assert_eq!(
        SentenceAnalysis::read("Mi vidas min.", &eo)
            .expect("reads eo bound min")
            .realize(&eo, &ru, &[])
            .expect("eo->ru bound min"),
        "Я вижу себя."
    );

    // 4. Linguistic honesty:
    //    - Reject Principle A Person/Number binding mismatches (`*I see himself.`,
    //      `*The dog sees myself.`).
    //    - Refuse Russian `Ребёнок видит себя.` -> English rather than guessing
    //      `himself` vs `herself` for gender-neutral `child`.
    assert!(
        SentenceAnalysis::read("I see himself.", &en).is_err(),
        "1st-person subject must reject 3rd-person reflexive `himself`"
    );
    assert!(
        SentenceAnalysis::read("The dog sees myself.", &en).is_err(),
        "3rd-person subject must reject 1st-person reflexive `myself`"
    );
    assert!(
        SentenceAnalysis::read("Ребёнок видит себя.", &ru)
            .expect("reads ru ребёнок себя")
            .realize(&ru, &en, &[])
            .is_err(),
        "must not guess `himself` vs `herself` for gender-neutral `child`"
    );
}

#[test]
fn wave9_world_languages_bring_builtin_profiles_to_90() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 90,
        "expected at least 90 built-in languages, found {}",
        languages.len()
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Javanese (jv) — Austronesian SVO with `ora` neg, `bakal` fut, `bisa` modal.
        ("jv", "The house is big.", "Omah gedhe.", "House is big."),
        (
            "jv",
            "The house is not big.",
            "Omah ora gedhe.",
            "House is not big.",
        ),
        (
            "jv",
            "The dog will see the house.",
            "Asu bakal ndeleng omah.",
            "Dog will see house.",
        ),
        // Sundanese (su) — Austronesian SVO with `teu` neg, `tiasa` modal.
        ("su", "The house is big.", "Imah gedé.", "House is big."),
        (
            "su",
            "The house is not big.",
            "Imah teu gedé.",
            "House is not big.",
        ),
        (
            "su",
            "The dog sees the house.",
            "Anjing ningali imah.",
            "Dog sees house.",
        ),
        // Malagasy (mg) — Austronesian VOS (`Mahita ny trano ny alika.`).
        (
            "mg",
            "The house is big.",
            "Lehibe ny trano.",
            "The house is big.",
        ),
        (
            "mg",
            "The house is not big.",
            "Tsy lehibe ny trano.",
            "The house is not big.",
        ),
        (
            "mg",
            "The dog sees the house.",
            "Mahita ny trano ny alika.",
            "The dog sees the house.",
        ),
        (
            "mg",
            "The child read the book.",
            "Namaky ny boky ny zaza.",
            "The child read the book.",
        ),
        // Maori (mi) — Polynesian VSO with macrons, `te` article, `kāore` neg.
        (
            "mi",
            "The house is big.",
            "Nui te whare.",
            "The house is big.",
        ),
        (
            "mi",
            "The house is not big.",
            "Kāore nui te whare.",
            "The house is not big.",
        ),
        (
            "mi",
            "The dog sees the house.",
            "Kite te kurī te whare.",
            "The dog sees the house.",
        ),
        // Quechua (qu) — Andean SOV with `-ta` accusative & synthetic `-rqa-`/`-nqa`.
        ("qu", "The house is big.", "Wasi hatun.", "House is big."),
        (
            "qu",
            "The dog sees the house.",
            "Allqu wasita rikun.",
            "Dog sees house.",
        ),
        (
            "qu",
            "The dog saw the house.",
            "Allqu wasita rikurqan.",
            "Dog saw house.",
        ),
        // Guarani (gn) — Tupian SVO with nasal diacritics & synthetic tense.
        ("gn", "The house is big.", "Óga tuicha.", "House is big."),
        (
            "gn",
            "The dog sees the house.",
            "Jagua ohecha óga.",
            "Dog sees house.",
        ),
        (
            "gn",
            "The child will read the book.",
            "Mitã omoñe'ẽta aranduka.",
            "Child will read book.",
        ),
        // Haitian Creole (ht) — Creole SVO with post-nominal `la`, `pa` neg, `pral` fut.
        (
            "ht",
            "The house is big.",
            "Kay la gwo.",
            "The house is big.",
        ),
        (
            "ht",
            "The house is not big.",
            "Kay la pa gwo.",
            "The house is not big.",
        ),
        (
            "ht",
            "The dog will see the house.",
            "Chen la pral wè kay la.",
            "The dog will see the house.",
        ),
        // Kinyarwanda (rw) — Bantu SVO with copula `ni` & fused negative `si`.
        ("rw", "The house is big.", "Inzu ni nini.", "House is big."),
        (
            "rw",
            "The house is not big.",
            "Inzu si nini.",
            "House is not big.",
        ),
        (
            "rw",
            "The dog sees the house.",
            "Imbwa ibona inzu.",
            "Dog sees house.",
        ),
        // Shona (sn) — Bantu SVO with bare predicates & synthetic tense prefixes.
        ("sn", "The house is big.", "Imba huru.", "House is big."),
        (
            "sn",
            "The dog sees the house.",
            "Imbwa inoona imba.",
            "Dog sees house.",
        ),
        (
            "sn",
            "The child will read the book.",
            "Mwana achaverenga bhuku.",
            "Child will read book.",
        ),
        // Kurdish / Kurmanji (ku) — Western Iranian SOV with copula `e` & fused negative `nîne`.
        ("ku", "The house is big.", "Xanî mezin e.", "House is big."),
        (
            "ku",
            "The house is not big.",
            "Xanî mezin nîne.",
            "House is not big.",
        ),
        (
            "ku",
            "The dog sees the house.",
            "Kûçik xanî dibîne.",
            "Dog sees house.",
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

    // Script & lexical detection across all 10 Wave-9 languages (including
    // Bengali-script Assamese `ৰ` disambiguation vs Bengali and Bantu rw/sn vs zu/sw).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("Omah gedhe.", "jv"),
        ("Imah gedé.", "su"),
        ("Mahita ny trano ny alika.", "mg"),
        ("Kite te kurī te whare.", "mi"),
        ("Allqu wasita rikun.", "qu"),
        ("Jagua ohecha óga.", "gn"),
        ("Kay la pa gwo.", "ht"),
        ("Inzu ni nini.", "rw"),
        ("Imbwa inoona imba.", "sn"),
        ("Xanî mezin e.", "ku"),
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
fn spanish_dative_and_reflexive_me_clitics_both_parse_cleanly() {
    let es = tag("es");
    let me_lo_da = SentenceAnalysis::read("Me lo da.", &es).expect("reads Me lo da.");
    let da_ind = me_lo_da
        .analysis
        .words
        .iter()
        .find(|w| w.lemma.as_deref() == Some("dar"))
        .expect("dar verb in Me lo da.");
    assert!(
        da_ind.features.iter().any(|f| f.to_string() == "Mood=Ind"),
        "Me lo da. should keep Mood=Ind, got {:?}",
        da_ind.features
    );
    assert!(
        da_ind.features.iter().any(|f| f.to_string() == "Person=3"),
        "Me lo da. should keep Person=3, got {:?}",
        da_ind.features
    );

    let damelo = SentenceAnalysis::read("Dámelo.", &es).expect("reads Dámelo.");
    let da_imp = damelo
        .analysis
        .words
        .iter()
        .find(|w| w.lemma.as_deref() == Some("dar"))
        .expect("dar verb in Dámelo.");
    assert!(
        da_imp.features.iter().any(|f| f.to_string() == "Mood=Imp"),
        "Dámelo. should narrow to Mood=Imp, got {:?}",
        da_imp.features
    );
    assert!(
        da_imp.features.iter().any(|f| f.to_string() == "Person=2"),
        "Dámelo. should narrow to Person=2, got {:?}",
        da_imp.features
    );

    SentenceAnalysis::read("Yo me veo.", &es).expect("reads Yo me veo.");
}

#[test]
fn subordinate_clause_preserves_compound_subject_while_object_still_splits_clause_coord() {
    let en = tag("en");
    let ru = tag("ru");

    let sub_compound = "The dog sees the house because the child and the man read the book.";
    let parsed = SentenceAnalysis::read(sub_compound, &en)
        .unwrap_or_else(|e| panic!("expected {sub_compound:?} to parse: {e}"));
    assert_eq!(
        parsed
            .realize(&en, &ru, &[])
            .expect("en -> ru subordinate compound subject"),
        "Собака видит дом, потому что ребёнок и человек читают книгу."
    );

    let obj_clause_coord = "The dog sees the house and the child reads the book.";
    let parsed_coord = SentenceAnalysis::read(obj_clause_coord, &en)
        .unwrap_or_else(|e| panic!("expected {obj_clause_coord:?} to parse: {e}"));
    assert_eq!(
        parsed_coord
            .realize(&en, &ru, &[])
            .expect("en -> ru object followed by clause coordination"),
        "Собака видит дом и ребёнок читает книгу."
    );
}

#[test]
fn inverted_disjunctive_question_agrees_with_nearest_conjunct() {
    let en = tag("en");
    SentenceAnalysis::read("Am I or the dog big?", &en)
        .expect("inverted disjunctive question should agree with adjacent `I`");
    SentenceAnalysis::read("You or the dog sees the house.", &en)
        .expect("subject-first disjunctive clause should agree with adjacent `the dog`");
    assert!(
        SentenceAnalysis::read("Is I or the dog big?", &en).is_err(),
        "inverted disjunctive question should reject 3sg copula next to `I`"
    );
}
