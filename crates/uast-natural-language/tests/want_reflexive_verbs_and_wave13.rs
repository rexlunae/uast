use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn want_nominal_and_infinitival_complements_cross_translate_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English `want to <V>` analysis lowers across all 6 languages
    //    (including English `to` <-> bare infinitive and German V2 bracket).
    let en_want_inf = SentenceAnalysis::read("The dog wants to see the house.", &en)
        .expect("reads en want to see");
    assert_eq!(
        en_want_inf.realize(&en, &en, &[]).expect("en->en want inf"),
        "The dog wants to see the house."
    );
    assert_eq!(
        en_want_inf.realize(&en, &ru, &[]).expect("en->ru want inf"),
        "Собака хочет видеть дом."
    );
    assert_eq!(
        en_want_inf.realize(&en, &de, &[]).expect("en->de want inf"),
        "Der Hund will das Haus sehen."
    );
    assert_eq!(
        en_want_inf.realize(&en, &fr, &[]).expect("en->fr want inf"),
        "Le chien veut voir la maison."
    );
    assert_eq!(
        en_want_inf.realize(&en, &es, &[]).expect("en->es want inf"),
        "El perro quiere ver la casa."
    );
    assert_eq!(
        en_want_inf.realize(&en, &eo, &[]).expect("en->eo want inf"),
        "La hundo volas vidi la domon."
    );

    // 2. Negation, past tense, 1st-person agreement, and polar questions on `want to <V>`.
    let en_neg = SentenceAnalysis::read("The dog does not want to see the house.", &en)
        .expect("reads en neg want");
    assert_eq!(
        en_neg.realize(&en, &ru, &[]).expect("en->ru neg want"),
        "Собака не хочет видеть дом."
    );
    assert_eq!(
        en_neg.realize(&en, &de, &[]).expect("en->de neg want"),
        "Der Hund will das Haus nicht sehen."
    );
    assert_eq!(
        en_neg.realize(&en, &fr, &[]).expect("en->fr neg want"),
        "Le chien ne veut pas voir la maison."
    );
    assert_eq!(
        en_neg.realize(&en, &es, &[]).expect("en->es neg want"),
        "El perro no quiere ver la casa."
    );
    assert_eq!(
        en_neg.realize(&en, &eo, &[]).expect("en->eo neg want"),
        "La hundo ne volas vidi la domon."
    );

    let en_past = SentenceAnalysis::read("The dog wanted to see the house.", &en)
        .expect("reads en past want");
    assert_eq!(
        en_past.realize(&en, &ru, &[]).expect("en->ru past want"),
        "Собака хотела видеть дом."
    );
    assert_eq!(
        en_past.realize(&en, &de, &[]).expect("en->de past want"),
        "Der Hund wollte das Haus sehen."
    );
    assert_eq!(
        en_past.realize(&en, &fr, &[]).expect("en->fr past want"),
        "Le chien voulait voir la maison."
    );
    assert_eq!(
        en_past.realize(&en, &es, &[]).expect("en->es past want"),
        "El perro quería ver la casa."
    );
    assert_eq!(
        en_past.realize(&en, &eo, &[]).expect("en->eo past want"),
        "La hundo volis vidi la domon."
    );

    let en_q = SentenceAnalysis::read("Does the dog want to see the house?", &en)
        .expect("reads en want question");
    assert_eq!(
        en_q.realize(&en, &de, &[]).expect("en->de want question"),
        "Will der Hund das Haus sehen?"
    );
    assert_eq!(
        SentenceAnalysis::read("Will der Hund das Haus sehen?", &de)
            .expect("reads de V1 want question")
            .realize(&de, &en, &[])
            .expect("de->en V1 want question"),
        "Does the dog want to see the house?"
    );

    // 3. Reverse parsing from RU, DE (main, negated, V2 subordinate), FR (incl. clitic), ES, EO.
    assert_eq!(
        SentenceAnalysis::read("Собака хочет видеть дом.", &ru)
            .expect("reads ru хочет видеть")
            .realize(&ru, &en, &[])
            .expect("ru->en хочет видеть"),
        "Dog wants to see house."
    );
    assert_eq!(
        SentenceAnalysis::read("Я хочу читать книгу.", &ru)
            .expect("reads ru 1sg хочу читать")
            .realize(&ru, &en, &[])
            .expect("ru->en 1sg хочу читать"),
        "I want to read book."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund will das Haus nicht sehen.", &de)
            .expect("reads de will ... nicht sehen")
            .realize(&de, &en, &[])
            .expect("de->en will ... nicht sehen"),
        "The dog does not want to see the house."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Haus ist groß, weil der Hund das Haus sehen will.", &de)
            .expect("reads de subordinate sehen will")
            .realize(&de, &en, &[])
            .expect("de->en subordinate sehen will"),
        "The house is big because the dog wants to see the house."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien veut voir la maison.", &fr)
            .expect("reads fr veut voir")
            .realize(&fr, &en, &[])
            .expect("fr->en veut voir"),
        "The dog wants to see the house."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien veut nous voir.", &fr)
            .expect("reads fr veut nous voir clitic")
            .realize(&fr, &en, &[])
            .expect("fr->en veut nous voir"),
        "The dog wants to see us."
    );
    let fr_veut_le = SentenceAnalysis::read("Le chien veut le voir.", &fr)
        .expect("reads fr veut le voir clitic");
    assert_eq!(
        fr_veut_le
            .realize(&fr, &fr, &[])
            .expect("fr->fr veut le voir round-trip"),
        "Le chien veut le voir."
    );
    assert!(
        fr_veut_le.realize(&fr, &en, &[]).is_err(),
        "ambiguous French masculine object clitic `le` (him vs it) must be honestly refused into English"
    );
    assert_eq!(
        SentenceAnalysis::read("El perro quiere ver la casa.", &es)
            .expect("reads es quiere ver")
            .realize(&es, &en, &[])
            .expect("es->en quiere ver"),
        "The dog wants to see the house."
    );
    assert_eq!(
        SentenceAnalysis::read("La hundo volas vidi la domon.", &eo)
            .expect("reads eo volas vidi")
            .realize(&eo, &en, &[])
            .expect("eo->en volas vidi"),
        "The dog wants to see the house."
    );

    // 4. Copular infinitive under `want` (`wants to be in the house`, `wants to be big`).
    assert_eq!(
        SentenceAnalysis::read("The dog wants to be in the house.", &en)
            .expect("reads en wants to be in house")
            .realize(&en, &ru, &[])
            .expect("en->ru wants to be in house"),
        "Собака хочет быть в доме."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака хочет быть в доме.", &ru)
            .expect("reads ru хочет быть в доме")
            .realize(&ru, &en, &[])
            .expect("ru->en хочет быть в доме"),
        "Dog wants to be in house."
    );

    // 5. Nominal direct object (`The child wants the book.`).
    let en_want_np =
        SentenceAnalysis::read("The child wants the book.", &en).expect("reads en want NP");
    assert_eq!(
        en_want_np.realize(&en, &ru, &[]).expect("en->ru want NP"),
        "Ребёнок хочет книгу."
    );
    assert_eq!(
        en_want_np.realize(&en, &de, &[]).expect("en->de want NP"),
        "Das Kind will das Buch."
    );
    assert_eq!(
        en_want_np.realize(&en, &fr, &[]).expect("en->fr want NP"),
        "L'enfant veut le livre."
    );
    assert_eq!(
        en_want_np.realize(&en, &es, &[]).expect("en->es want NP"),
        "El niño quiere el libro."
    );
    assert_eq!(
        en_want_np.realize(&en, &eo, &[]).expect("en->eo want NP"),
        "La infano volas la libron."
    );

    // 6. Ungrammatical complements are rejected honestly.
    assert!(
        SentenceAnalysis::read("The dog wants to sees the house.", &en).is_err(),
        "English `wants to` must reject finite `sees`"
    );
    assert!(
        SentenceAnalysis::read("The dog wants see the house.", &en).is_err(),
        "English `wants` must require `to` before bare infinitive `see`"
    );
    assert!(
        SentenceAnalysis::read("Собака хочет видит дом.", &ru).is_err(),
        "Russian `хочет` must reject finite `видит`"
    );
    assert!(
        SentenceAnalysis::read("Der Hund will das Haus sieht.", &de).is_err(),
        "German `will` bracket must reject finite `sieht`"
    );
    assert!(
        SentenceAnalysis::read("Le chien veut voit la maison.", &fr).is_err(),
        "French `veut` must reject finite `voit`"
    );

    // 7. Review fixes: complement negation scope, German V2 dative recipients,
    //    subject-control reflexive binding, German/Spanish locative/adjectival
    //    infinitives, and Spanish infinitival enclitic fusion.
    let ru_comp_neg = SentenceAnalysis::read("Собака хочет не видеть дом.", &ru)
        .expect("reads ru complement negation хочет не видеть");
    assert_eq!(
        ru_comp_neg
            .realize(&ru, &ru, &[])
            .expect("ru->ru хочет не видеть preserves scope"),
        "Собака хочет не видеть дом."
    );
    assert_eq!(
        ru_comp_neg
            .realize(&ru, &en, &[])
            .expect("ru->en wants not to see"),
        "Dog wants not to see house."
    );
    assert!(
        ru_comp_neg.realize(&ru, &de, &[]).is_err(),
        "German V2 `wollen` must refuse negated infinitival complement rather than conflating scope"
    );

    let en_comp_neg = SentenceAnalysis::read("The dog wants not to see the house.", &en)
        .expect("reads en wants not to see");
    assert_eq!(
        en_comp_neg
            .realize(&en, &en, &[])
            .expect("en->en wants not to see"),
        "The dog wants not to see the house."
    );
    assert_eq!(
        en_comp_neg
            .realize(&en, &ru, &[])
            .expect("en->ru хочет не видеть"),
        "Собака хочет не видеть дом."
    );
    assert_eq!(
        en_comp_neg
            .realize(&en, &fr, &[])
            .expect("en->fr veut ne pas voir"),
        "Le chien veut ne pas voir la maison."
    );
    assert_eq!(
        en_comp_neg
            .realize(&en, &es, &[])
            .expect("en->es quiere no ver"),
        "El perro quiere no ver la casa."
    );
    assert_eq!(
        en_comp_neg
            .realize(&en, &eo, &[])
            .expect("en->eo volas ne vidi"),
        "La hundo volas ne vidi la domon."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien veut ne pas voir la maison.", &fr)
            .expect("reads fr veut ne pas voir")
            .realize(&fr, &en, &[])
            .expect("fr->en wants not to see"),
        "The dog wants not to see the house."
    );

    // German V2 `will` with dative recipient (`dem Kind`) attaches `Iobj` to `geben`, not `will`.
    let de_give = SentenceAnalysis::read("Der Mann will dem Kind das Buch geben.", &de)
        .expect("reads de will dem Kind das Buch geben");
    let geben_idx = de_give
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("geben"))
        .expect("geben node");
    let kind_node = de_give
        .analysis
        .words
        .iter()
        .find(|w| w.form.eq_ignore_ascii_case("Kind"))
        .expect("Kind node");
    assert_eq!(
        kind_node.head,
        Some(geben_idx),
        "German dative recipient `dem Kind` must attach to infinitive `geben`, not `will`"
    );
    assert_eq!(
        de_give
            .realize(&de, &en, &[])
            .expect("de->en wants to give"),
        "The man wants to give the child the book."
    );
    assert_eq!(
        SentenceAnalysis::read("The man wants to give the child the book.", &en)
            .expect("reads en wants to give")
            .realize(&en, &de, &[])
            .expect("en->de will dem Kind das Buch geben"),
        "Der Mann will dem Kind das Buch geben."
    );

    // Subject-control reflexive binding across `Xcomp` (`Je veux me voir.` <-> `I want to see myself.`).
    let fr_refl =
        SentenceAnalysis::read("Je veux me voir.", &fr).expect("reads fr Je veux me voir");
    assert_eq!(
        fr_refl.realize(&fr, &en, &[]).expect("fr->en myself"),
        "I want to see myself."
    );
    assert_eq!(
        fr_refl.realize(&fr, &ru, &[]).expect("fr->ru себя"),
        "Я хочу видеть себя."
    );
    let en_refl = SentenceAnalysis::read("I want to see myself.", &en)
        .expect("reads en I want to see myself");
    assert_eq!(
        en_refl
            .realize(&en, &fr, &[])
            .expect("en->fr Je veux me voir"),
        "Je veux me voir."
    );
    assert_eq!(
        en_refl
            .realize(&en, &de, &[])
            .expect("en->de Ich will mich sehen"),
        "Ich will mich sehen."
    );
    assert_eq!(
        en_refl
            .realize(&en, &es, &[])
            .expect("en->es Yo quiero verme"),
        "Yo quiero verme."
    );

    // Spanish infinitival enclitic fusion (`verme`) & reanalysis.
    let en_see_me =
        SentenceAnalysis::read("The dog wants to see me.", &en).expect("reads en wants to see me");
    assert_eq!(
        en_see_me
            .realize(&en, &es, &[])
            .expect("en->es quiere verme"),
        "El perro quiere verme."
    );
    assert_eq!(
        SentenceAnalysis::read("El perro quiere verme.", &es)
            .expect("reads es quiere verme")
            .realize(&es, &en, &[])
            .expect("es->en quiere verme"),
        "The dog wants to see me."
    );
    assert_eq!(
        SentenceAnalysis::read("Yo quiero verme.", &es)
            .expect("reads es Yo quiero verme")
            .realize(&es, &en, &[])
            .expect("es->en Yo quiero verme"),
        "I want to see myself."
    );
    // Spanish ditransitive enclitic (`darme el libro`) assigns `Iobj(me)` + `Obj(libro)`.
    let es_darme = SentenceAnalysis::read("El niño quiere darme el libro.", &es)
        .expect("reads es quiere darme el libro");
    let dar_idx = es_darme
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("dar"))
        .expect("dar node");
    let me_node = es_darme
        .analysis
        .words
        .iter()
        .find(|w| w.form.eq_ignore_ascii_case("me"))
        .expect("me node");
    let libro_node = es_darme
        .analysis
        .words
        .iter()
        .find(|w| w.form.eq_ignore_ascii_case("libro"))
        .expect("libro node");
    assert_eq!(me_node.head, Some(dar_idx));
    assert_eq!(
        me_node.relation.relation,
        uast_core::UniversalRelation::Iobj
    );
    assert_eq!(libro_node.head, Some(dar_idx));
    assert_eq!(
        libro_node.relation.relation,
        uast_core::UniversalRelation::Obj
    );
    assert_eq!(
        es_darme
            .realize(&es, &en, &[])
            .expect("es->en darme el libro"),
        "The child wants to give me the book."
    );
    // An intervening adverb (`también`) does not block `darme` from filling `Iobj`
    // before the explicit direct object `el libro`.
    let es_darme_adv = SentenceAnalysis::read("El niño quiere darme también el libro.", &es)
        .expect("reads es quiere darme también el libro");
    let dar_adv_idx = es_darme_adv
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("dar"))
        .expect("dar node with adv");
    let me_adv_node = es_darme_adv
        .analysis
        .words
        .iter()
        .find(|w| w.form.eq_ignore_ascii_case("me"))
        .expect("me node with adv");
    let libro_adv_node = es_darme_adv
        .analysis
        .words
        .iter()
        .find(|w| w.form.eq_ignore_ascii_case("libro"))
        .expect("libro node with adv");
    assert_eq!(me_adv_node.head, Some(dar_adv_idx));
    assert_eq!(
        me_adv_node.relation.relation,
        uast_core::UniversalRelation::Iobj
    );
    assert_eq!(libro_adv_node.head, Some(dar_adv_idx));
    assert_eq!(
        libro_adv_node.relation.relation,
        uast_core::UniversalRelation::Obj
    );
    assert_eq!(
        es_darme_adv
            .realize(&es, &en, &[])
            .expect("es->en darme también el libro"),
        "The child wants to give me the book also."
    );
    // Spanish spurious `se` (`Yo quiero dárselo.`) is non-reflexive dative `Iobj`
    // rather than a 3rd-person reflexive clashing with 1sg `yo`; unknown recipient
    // gender/number is honestly preserved rather than guessed into English.
    let es_darselo =
        SentenceAnalysis::read("Yo quiero dárselo.", &es).expect("reads es Yo quiero dárselo");
    let se_node = es_darselo
        .analysis
        .words
        .iter()
        .find(|w| w.form.eq_ignore_ascii_case("se"))
        .expect("se node");
    assert_eq!(
        se_node.relation.relation,
        uast_core::UniversalRelation::Iobj
    );
    assert!(
        !se_node
            .features
            .iter()
            .any(|f| f.name == uast_core::FeatureName::REFLEX),
        "spurious dative `se` in `dárselo` must not be tagged reflexive"
    );
    assert!(
        es_darselo.realize(&es, &en, &[]).is_err(),
        "ambiguous 3rd-person recipient `se` in `dárselo` must not guess English gender/number"
    );
    // German V2 copular infinitive with multiple obliques (`im Haus mit dem Kind sein`)
    // honestly declines rather than silently attaching `im Haus` to matrix `will`.
    assert!(
        SentenceAnalysis::read("Der Mann will im Haus mit dem Kind sein.", &de).is_err(),
        "ambiguous multi-oblique attachment before German infinitive copula `sein` must be refused"
    );

    // German V2 & Spanish locative/adjectival copular infinitives round-trip.
    let en_want_loc = SentenceAnalysis::read("The dog wants to be in the house.", &en)
        .expect("reads en wants to be in house");
    assert_eq!(
        en_want_loc
            .realize(&en, &de, &[])
            .expect("en->de will im Haus sein"),
        "Der Hund will im Haus sein."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund will im Haus sein.", &de)
            .expect("reads de will im Haus sein")
            .realize(&de, &en, &[])
            .expect("de->en will im Haus sein"),
        "The dog wants to be in the house."
    );
    assert_eq!(
        en_want_loc
            .realize(&en, &es, &[])
            .expect("en->es quiere estar en la casa"),
        "El perro quiere estar en la casa."
    );
    assert_eq!(
        SentenceAnalysis::read("El perro quiere estar en la casa.", &es)
            .expect("reads es quiere estar en la casa")
            .realize(&es, &en, &[])
            .expect("es->en quiere estar en la casa"),
        "The dog wants to be in the house."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog wants to be big.", &en)
            .expect("reads en wants to be big")
            .realize(&en, &de, &[])
            .expect("en->de will groß sein"),
        "Der Hund will groß sein."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund will groß sein.", &de)
            .expect("reads de will groß sein")
            .realize(&de, &en, &[])
            .expect("de->en will groß sein"),
        "The dog wants to be big."
    );
}

#[test]
fn russian_reflexive_middle_and_genitive_governing_verbs_cross_translate_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Russian genitive-governing reflexive `бояться` (`uast:fear`) <->
    //    accusative-governing `fear`/`fürchten`/`craindre`/`temer`/`timi`.
    let en_fear =
        SentenceAnalysis::read("The child fears the dog.", &en).expect("reads en child fears dog");
    assert_eq!(
        en_fear
            .realize(&en, &ru, &[])
            .expect("en->ru бояться + Gen"),
        "Ребёнок боится собаки."
    );
    assert_eq!(
        en_fear.realize(&en, &de, &[]).expect("en->de fürchten"),
        "Das Kind fürchtet den Hund."
    );
    assert_eq!(
        en_fear.realize(&en, &fr, &[]).expect("en->fr craindre"),
        "L'enfant craint le chien."
    );
    assert_eq!(
        en_fear.realize(&en, &es, &[]).expect("en->es temer"),
        "El niño teme el perro."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog fears the child.", &en)
            .expect("reads en dog fears child")
            .realize(&en, &es, &[])
            .expect("en->es temer personal a"),
        "El perro teme al niño."
    );
    assert_eq!(
        en_fear.realize(&en, &eo, &[]).expect("en->eo timi"),
        "La infano timas la hundon."
    );

    let ru_fear =
        SentenceAnalysis::read("Собака боится дома.", &ru).expect("reads ru боится дома (Gen)");
    assert_eq!(
        ru_fear.realize(&ru, &en, &[]).expect("ru->en бояться"),
        "Dog fears house."
    );
    assert_eq!(
        ru_fear.realize(&ru, &de, &[]).expect("ru->de бояться"),
        "Hund fürchtet Haus."
    );
    assert_eq!(
        ru_fear
            .realize(&ru, &ru, &[])
            .expect("ru->ru бояться round-trip"),
        "Собака боится дома."
    );

    // Russian `бояться` rejects accusative objects (`*дом`, `*собаку`).
    assert!(
        SentenceAnalysis::read("Собака боится дом.", &ru).is_err(),
        "Russian `бояться` must reject accusative `дом` and require genitive `дома`"
    );
    assert!(
        SentenceAnalysis::read("Ребёнок боится собаку.", &ru).is_err(),
        "Russian `бояться` must reject accusative `собаку` and require genitive `собаки`"
    );

    // Russian `бояться` with counted numeral objects (five, paucal two, and coordinated).
    assert_eq!(
        SentenceAnalysis::read("The dog fears five houses.", &en)
            .expect("reads en fears five houses")
            .realize(&en, &ru, &[])
            .expect("en->ru боится пяти домов"),
        "Собака боится пяти домов."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog fears two houses.", &en)
            .expect("reads en fears two houses")
            .realize(&en, &ru, &[])
            .expect("en->ru боится двух домов"),
        "Собака боится двух домов."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog fears two houses and five books.", &en)
            .expect("reads en fears two houses and five books")
            .realize(&en, &ru, &[])
            .expect("en->ru coordinated genitive numerals"),
        "Собака боится двух домов и пяти книг."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака боится пяти домов.", &ru)
            .expect("reads ru боится пяти домов")
            .realize(&ru, &en, &[])
            .expect("ru->en боится пяти домов"),
        "Dog fears five houses."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака боится двух домов.", &ru)
            .expect("reads ru боится двух домов")
            .realize(&ru, &en, &[])
            .expect("ru->en боится двух домов"),
        "Dog fears two houses."
    );

    // 2. Russian intransitive `-ся`/`-сь` middle verbs (`смеяться`, `учиться`)
    //    with `-ся`/`-сь` phonological alternation (`смеётся`/`смеюсь`/`смеялась`).
    let en_laugh = SentenceAnalysis::read("The child laughs.", &en).expect("reads en laughs");
    assert_eq!(
        en_laugh.realize(&en, &ru, &[]).expect("en->ru смеётся"),
        "Ребёнок смеётся."
    );
    assert_eq!(
        en_laugh.realize(&en, &de, &[]).expect("en->de lacht"),
        "Das Kind lacht."
    );
    assert_eq!(
        en_laugh.realize(&en, &fr, &[]).expect("en->fr rit"),
        "L'enfant rit."
    );
    assert_eq!(
        en_laugh.realize(&en, &es, &[]).expect("en->es ríe"),
        "El niño ríe."
    );
    assert_eq!(
        en_laugh.realize(&en, &eo, &[]).expect("en->eo ridas"),
        "La infano ridas."
    );

    assert_eq!(
        SentenceAnalysis::read("Я учусь.", &ru)
            .expect("reads ru 1sg учусь (-сь after vowel)")
            .realize(&ru, &en, &[])
            .expect("ru->en учусь"),
        "I learn."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog learned.", &en)
            .expect("reads en past learned")
            .realize(&en, &ru, &[])
            .expect("en->ru fem past училась"),
        "Собака училась."
    );
}

#[test]
fn wave13_world_languages_bring_builtin_profiles_to_130() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 130,
        "expected at least 130 built-in languages"
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Romansh (rm) — Rhaeto-Romance SVO with `il`/`la`, gender agreement, `betg`.
        (
            "rm",
            "The house is big.",
            "La chasa è gronda.",
            "The house is big.",
        ),
        (
            "rm",
            "The house is not big.",
            "La chasa è betg gronda.",
            "The house is not big.",
        ),
        (
            "rm",
            "The dog sees the house.",
            "Il chaun vesa la chasa.",
            "The dog sees the house.",
        ),
        // Corsican (co) — Italo-Dalmatian Romance SVO with `u`/`a`, `hè`, `ùn`.
        (
            "co",
            "The house is big.",
            "A casa hè grande.",
            "The house is big.",
        ),
        (
            "co",
            "The house is not big.",
            "A casa ùn hè grande.",
            "The house is not big.",
        ),
        (
            "co",
            "The dog sees the house.",
            "U cane vede a casa.",
            "The dog sees the house.",
        ),
        // Manx (gv) — Goidelic Celtic VSO with `ta`/`cha nel`, future `hee`,
        // past `honnick`, and negative past `cha vaik`.
        (
            "gv",
            "The house is big.",
            "Ta yn thie mooar.",
            "The house is big.",
        ),
        (
            "gv",
            "The house is not big.",
            "Cha nel yn thie mooar.",
            "The house is not big.",
        ),
        (
            "gv",
            "The dog will see the house.",
            "Hee yn moddey yn thie.",
            "The dog will see the house.",
        ),
        (
            "gv",
            "The dog saw the house.",
            "Honnick yn moddey yn thie.",
            "The dog saw the house.",
        ),
        (
            "gv",
            "The dog did not see the house.",
            "Cha vaik yn moddey yn thie.",
            "The dog did not see the house.",
        ),
        // Cornish (kw) — Brythonic Celtic SVO with `an`, `yw`, `nyns`.
        (
            "kw",
            "The house is big.",
            "An chi yw bras.",
            "The house is big.",
        ),
        (
            "kw",
            "The house is not big.",
            "An chi nyns yw bras.",
            "The house is not big.",
        ),
        (
            "kw",
            "The dog sees the house.",
            "An ki gwel an chi.",
            "The dog sees the house.",
        ),
        // Mari (chm) — Uralic Cyrillic SOV with `огыл` & `-ым` accusative.
        ("chm", "The house is big.", "Пӧрт кугу.", "House is big."),
        (
            "chm",
            "The house is not big.",
            "Пӧрт кугу огыл.",
            "House is not big.",
        ),
        (
            "chm",
            "The dog sees the house.",
            "Пий пӧртым ужеш.",
            "Dog sees house.",
        ),
        // Udmurt (udm) — Permic Uralic Cyrillic SOV with `ӧвӧл` & `-ез` accusative.
        ("udm", "The house is big.", "Корка бадӟым.", "House is big."),
        (
            "udm",
            "The house is not big.",
            "Корка бадӟым ӧвӧл.",
            "House is not big.",
        ),
        (
            "udm",
            "The dog sees the house.",
            "Пуны коркаез адӟе.",
            "Dog sees house.",
        ),
        // Komi (kv) — Permic Uralic Cyrillic SVO with `абу`.
        ("kv", "The house is big.", "Керка ыджыд.", "House is big."),
        (
            "kv",
            "The house is not big.",
            "Керка абу ыджыд.",
            "House is not big.",
        ),
        (
            "kv",
            "The dog sees the house.",
            "Пон аддзӧ керка.",
            "Dog sees house.",
        ),
        // Buryat (bua) — Mongolic Cyrillic SOV with `бэшэ`.
        ("bua", "The house is big.", "Гэр томо.", "House is big."),
        (
            "bua",
            "The house is not big.",
            "Гэр томо бэшэ.",
            "House is not big.",
        ),
        (
            "bua",
            "The dog sees the house.",
            "Нохой гэр харана.",
            "Dog sees house.",
        ),
        // Fula (ff) — Atlantic Niger-Congo SVO with `wonaa` and singular/plural nouns.
        ("ff", "The house is big.", "Suudu mawndu.", "House is big."),
        (
            "ff",
            "The house is not big.",
            "Suudu wonaa mawndu.",
            "House is not big.",
        ),
        (
            "ff",
            "The dog sees the house.",
            "Rawaandu yiyata suudu.",
            "Dog sees house.",
        ),
        (
            "ff",
            "The child reads the book.",
            "Suka jangata deftere.",
            "Child reads book.",
        ),
        (
            "ff",
            "The children read the books.",
            "Sukaaɓe jangata defte.",
            "Children read books.",
        ),
        // Nahuatl (nah) — Uto-Aztecan SVO with `amo` & object-prefixed verbs.
        ("nah", "The house is big.", "Kalli weyi.", "House is big."),
        (
            "nah",
            "The house is not big.",
            "Kalli amo weyi.",
            "House is not big.",
        ),
        (
            "nah",
            "The dog sees the house.",
            "Chichi kitta kalli.",
            "Dog sees house.",
        ),
        (
            "nah",
            "The child reads the book.",
            "Konetl kipowa amoxtli.",
            "Child reads book.",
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

    // Lexical & script detection across all 10 Wave-13 languages (130 built-ins!).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("Il chaun vesa la chasa.", "rm"),
        ("A casa ùn hè grande.", "co"),
        ("Cha nel yn thie mooar.", "gv"),
        ("An chi nyns yw bras.", "kw"),
        ("Пий пӧртым ужеш.", "chm"),
        ("Пуны коркаез адӟе.", "udm"),
        ("Пон аддзӧ керка.", "kv"),
        ("Нохой гэр харана.", "bua"),
        ("Rawaandu yiyata suudu.", "ff"),
        ("Chichi kitta kalli.", "nah"),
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

    // Manx present tense on lexical `see` (`fakin`) is honestly refused until
    // periphrastic `ta ... fakin` is modeled, rather than emitting future `hee`.
    let gv = tag("gv");
    assert!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .expect("reads en present")
            .realize(&en, &gv, &[])
            .is_err(),
        "Manx must not emit future `hee` for present-tense English `sees`"
    );
}
