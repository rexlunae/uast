use uast_core::LanguageTag;
use uast_natural_language::SentenceAnalysis;

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a valid language tag")
}

#[test]
fn russian_past_copula_past_verbs_comitative_and_become() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let es = tag("es");
    let fr = tag("fr");
    let ja = tag("ja");

    // 1. One English analysis ("The house was big.") -> 5 targets including
    // Russian past masculine copula (`Дом был большой.`).
    let en_was_house = SentenceAnalysis::read("The house was big.", &en).expect("reads en past");
    assert_eq!(
        en_was_house
            .realize(&en, &ru, &[])
            .expect("en -> ru masc past copula"),
        "Дом был большой."
    );
    assert_eq!(
        en_was_house
            .realize(&en, &de, &[])
            .expect("en -> de past copula"),
        "Das Haus war groß."
    );
    assert_eq!(
        en_was_house
            .realize(&en, &es, &[])
            .expect("en -> es past copula"),
        "La casa era grande."
    );
    assert_eq!(
        en_was_house
            .realize(&en, &fr, &[])
            .expect("en -> fr past copula"),
        "La maison était grande."
    );
    assert_eq!(
        en_was_house
            .realize(&en, &ja, &[])
            .expect("en -> ja past i-adj"),
        "家が大きかった。"
    );

    // 2. Russian feminine & plural past copula agreement (`была`, `были`).
    let en_was_book = SentenceAnalysis::read("The book was big.", &en).expect("reads en book");
    assert_eq!(
        en_was_book
            .realize(&en, &ru, &[])
            .expect("en -> ru fem past copula"),
        "Книга была большая."
    );
    let en_were_houses =
        SentenceAnalysis::read("The houses were big.", &en).expect("reads en plural past");
    assert_eq!(
        en_were_houses
            .realize(&en, &ru, &[])
            .expect("en -> ru plur past copula"),
        "Дома были большие."
    );

    // 3. Negated past copula across languages (`не` before `был`/`была`).
    let en_was_not =
        SentenceAnalysis::read("The house was not big.", &en).expect("reads en neg past");
    assert_eq!(
        en_was_not
            .realize(&en, &ru, &[])
            .expect("en neg past -> ru"),
        "Дом не был большой."
    );
    assert_eq!(
        en_was_not
            .realize(&en, &de, &[])
            .expect("en neg past -> de"),
        "Das Haus war nicht groß."
    );
    assert_eq!(
        en_was_not
            .realize(&en, &es, &[])
            .expect("en neg past -> es"),
        "La casa no era grande."
    );
    assert_eq!(
        en_was_not
            .realize(&en, &fr, &[])
            .expect("en neg past -> fr"),
        "La maison n'était pas grande."
    );

    // 4. Japanese bare past i-adjective -> Russian past copula (`быть` inserted
    // even though Russian is `Predicate::Bare` in present tense).
    let ja_past = SentenceAnalysis::read("家は大きかった。", &ja).expect("reads ja past i-adj");
    assert_eq!(
        ja_past.realize(&ja, &ru, &[]).expect("ja past i-adj -> ru"),
        "Дом был большой."
    );
    let ja_past_neg =
        SentenceAnalysis::read("本は大きくなかった。", &ja).expect("reads ja neg past i-adj");
    assert_eq!(
        ja_past_neg
            .realize(&ja, &ru, &[])
            .expect("ja neg past i-adj -> ru fem"),
        "Книга не была большая."
    );

    // 5. One Russian past copular analysis lowers to 5 targets without reparsing.
    let ru_past_neg =
        SentenceAnalysis::read("Книга не была большая.", &ru).expect("reads ru neg past copula");
    assert_eq!(
        ru_past_neg.realize(&ru, &en, &[]).expect("ru -> en"),
        "Book was not big."
    );
    assert_eq!(
        ru_past_neg.realize(&ru, &ja, &[]).expect("ru -> ja"),
        "本が大きくなかった。"
    );
    assert_eq!(
        ru_past_neg
            .realize(&ru, &ru, &[])
            .expect("ru -> ru round-trip"),
        "Книга не была большая."
    );
    let ru_past_house =
        SentenceAnalysis::read("Дом не был большой.", &ru).expect("reads ru masc neg past");
    assert_eq!(
        ru_past_house.realize(&ru, &de, &[]).expect("ru -> de"),
        "Haus war nicht groß."
    );
    assert_eq!(
        ru_past_house.realize(&ru, &es, &[]).expect("ru -> es"),
        "Casa no era grande."
    );
    assert_eq!(
        ru_past_house.realize(&ru, &fr, &[]).expect("ru -> fr"),
        "Maison n'était pas grande."
    );

    // 6. Russian past-tense verb gender/number agreement (`видел`/`видела`/`видели`).
    let en_dog_saw =
        SentenceAnalysis::read("The dog saw the house.", &en).expect("reads en dog saw");
    assert_eq!(
        en_dog_saw
            .realize(&en, &ru, &[])
            .expect("en -> ru fem past verb"),
        "Собака видела дом."
    );
    assert_eq!(
        en_dog_saw
            .realize(&en, &de, &[])
            .expect("en -> de past verb"),
        "Der Hund sah das Haus."
    );
    assert_eq!(
        en_dog_saw
            .realize(&en, &es, &[])
            .expect("en -> es past verb"),
        "El perro vio la casa."
    );
    assert_eq!(
        en_dog_saw
            .realize(&en, &fr, &[])
            .expect("en -> fr past verb"),
        "Le chien voyait la maison."
    );
    let en_man_saw =
        SentenceAnalysis::read("The man saw the house.", &en).expect("reads en man saw");
    assert_eq!(
        en_man_saw
            .realize(&en, &ru, &[])
            .expect("en -> ru masc past verb"),
        "Человек видел дом."
    );
    let ru_dog_saw =
        SentenceAnalysis::read("Собака видела дом.", &ru).expect("reads ru fem past verb");
    assert_eq!(
        ru_dog_saw
            .realize(&ru, &en, &[])
            .expect("ru past verb -> en"),
        "Dog saw house."
    );
    assert_eq!(
        ru_dog_saw
            .realize(&ru, &de, &[])
            .expect("ru past verb -> de"),
        "Hund sah Haus."
    );
    assert_eq!(
        ru_dog_saw
            .realize(&ru, &es, &[])
            .expect("ru past verb -> es"),
        "Perro vio casa."
    );
    assert_eq!(
        ru_dog_saw
            .realize(&ru, &fr, &[])
            .expect("ru past verb -> fr"),
        "Chien voyait maison."
    );

    // 7. Russian comitative instrumental (`с собакой`) and change-of-state (`стать` + Ins).
    let en_with_dog =
        SentenceAnalysis::read("The man sees the house with the dog.", &en).expect("reads en with");
    assert_eq!(
        en_with_dog
            .realize(&en, &ru, &[])
            .expect("en with -> ru Case=Ins"),
        "Человек видит дом с собакой."
    );
    let ru_with_dog =
        SentenceAnalysis::read("Человек видит дом с собакой.", &ru).expect("reads ru с + Case=Ins");
    assert_eq!(
        ru_with_dog.realize(&ru, &en, &[]).expect("ru с -> en with"),
        "Man sees house with dog."
    );
    let en_became_house =
        SentenceAnalysis::read("The house became big.", &en).expect("reads en became");
    assert_eq!(
        en_became_house
            .realize(&en, &ru, &[])
            .expect("en became -> ru стал большим"),
        "Дом стал большим."
    );
    let en_became_book =
        SentenceAnalysis::read("The book became big.", &en).expect("reads en book became");
    assert_eq!(
        en_became_book
            .realize(&en, &ru, &[])
            .expect("en book became -> ru стала большой"),
        "Книга стала большой."
    );
    let ru_became =
        SentenceAnalysis::read("Дом стал большим.", &ru).expect("reads ru стал большим");
    assert_eq!(
        ru_became
            .realize(&ru, &en, &[])
            .expect("ru стал -> en became"),
        "House became big."
    );
    assert_eq!(
        ru_became
            .realize(&ru, &de, &[])
            .expect("ru стал -> de wurde"),
        "Haus wurde groß."
    );
    assert_eq!(
        ru_became
            .realize(&ru, &fr, &[])
            .expect("ru стал -> fr devenait"),
        "Maison devenait grande."
    );
}

#[test]
fn french_bipartite_negation_and_elision_cross_all_languages() {
    let en = tag("en");
    let fr = tag("fr");
    let ru = tag("ru");
    let de = tag("de");
    let es = tag("es");
    let ja = tag("ja");

    // 1. English negated copular & verbal clauses -> French `ne ... pas` with elision.
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .expect("reads en neg copula")
            .realize(&en, &fr, &[])
            .expect("en -> fr n'est pas"),
        "La maison n'est pas grande."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog does not see the house.", &en)
            .expect("reads en neg verb")
            .realize(&en, &fr, &[])
            .expect("en -> fr ne voit pas"),
        "Le chien ne voit pas la maison."
    );

    // 2. One French negated analysis realizes to 6 targets without reparsing.
    let fr_neg_cop =
        SentenceAnalysis::read("La maison n'est pas grande.", &fr).expect("reads fr n'est pas");
    assert_eq!(
        fr_neg_cop.realize(&fr, &fr, &[]).expect("fr round-trip"),
        "La maison n'est pas grande."
    );
    assert_eq!(
        fr_neg_cop.realize(&fr, &en, &[]).expect("fr -> en"),
        "The house is not big."
    );
    assert_eq!(
        fr_neg_cop.realize(&fr, &ru, &[]).expect("fr -> ru"),
        "Дом не большой."
    );
    assert_eq!(
        fr_neg_cop.realize(&fr, &de, &[]).expect("fr -> de"),
        "Das Haus ist nicht groß."
    );
    assert_eq!(
        fr_neg_cop.realize(&fr, &es, &[]).expect("fr -> es"),
        "La casa no es grande."
    );
    assert_eq!(
        fr_neg_cop.realize(&fr, &ja, &[]).expect("fr -> ja"),
        "家が大きくない。"
    );

    // 3. French negated verbal clause (`ne voit pas`) -> English, Russian, German, Spanish.
    let fr_neg_verb = SentenceAnalysis::read("Le chien ne voit pas la maison.", &fr)
        .expect("reads fr ne voit pas");
    assert_eq!(
        fr_neg_verb
            .realize(&fr, &fr, &[])
            .expect("fr verb round-trip"),
        "Le chien ne voit pas la maison."
    );
    assert_eq!(
        fr_neg_verb.realize(&fr, &en, &[]).expect("fr verb -> en"),
        "The dog does not see the house."
    );
    assert_eq!(
        fr_neg_verb.realize(&fr, &ru, &[]).expect("fr verb -> ru"),
        "Собака не видит дом."
    );
    assert_eq!(
        fr_neg_verb.realize(&fr, &de, &[]).expect("fr verb -> de"),
        "Der Hund sieht das Haus nicht."
    );
    assert_eq!(
        fr_neg_verb.realize(&fr, &es, &[]).expect("fr verb -> es"),
        "El perro no ve la casa."
    );
}

#[test]
fn cross_lingual_modals_including_german_v2_and_subordinate_brackets() {
    let en = tag("en");
    let de = tag("de");
    let ru = tag("ru");
    let es = tag("es");
    let fr = tag("fr");
    let ja = tag("ja");

    // 1. One English modal analysis realizes across German (V2 bracket), Russian,
    // Spanish, and French without reparsing.
    let en_can = SentenceAnalysis::read("The dog can see the house.", &en).expect("reads en modal");
    assert_eq!(
        en_can.realize(&en, &de, &[]).expect("en modal -> de V2"),
        "Der Hund kann das Haus sehen."
    );
    assert_eq!(
        en_can.realize(&en, &ru, &[]).expect("en modal -> ru"),
        "Собака может видеть дом."
    );
    assert_eq!(
        en_can.realize(&en, &es, &[]).expect("en modal -> es"),
        "El perro puede ver la casa."
    );
    assert_eq!(
        en_can.realize(&en, &fr, &[]).expect("en modal -> fr"),
        "Le chien peut voir la maison."
    );

    // 2. Negated modal across all 5 European languages.
    let en_cannot =
        SentenceAnalysis::read("The dog can not see the house.", &en).expect("reads en neg modal");
    assert_eq!(
        en_cannot
            .realize(&en, &de, &[])
            .expect("en neg modal -> de V2"),
        "Der Hund kann das Haus nicht sehen."
    );
    assert_eq!(
        en_cannot
            .realize(&en, &ru, &[])
            .expect("en neg modal -> ru"),
        "Собака не может видеть дом."
    );
    assert_eq!(
        en_cannot
            .realize(&en, &es, &[])
            .expect("en neg modal -> es"),
        "El perro no puede ver la casa."
    );
    assert_eq!(
        en_cannot
            .realize(&en, &fr, &[])
            .expect("en neg modal -> fr"),
        "Le chien ne peut pas voir la maison."
    );

    // 3. Reading German V2 modal, negated modal, polar question, and subordinate
    // verb-final modal cluster (`weil ... sehen kann`).
    let de_modal = SentenceAnalysis::read("Der Hund kann den Mann nicht sehen.", &de)
        .expect("reads de V2 neg modal");
    assert_eq!(
        de_modal.realize(&de, &en, &[]).expect("de V2 modal -> en"),
        "The dog can not see the man."
    );
    assert_eq!(
        de_modal.realize(&de, &ru, &[]).expect("de V2 modal -> ru"),
        "Собака не может видеть человека."
    );
    assert_eq!(
        de_modal
            .realize(&de, &de, &[])
            .expect("de V2 modal round-trip"),
        "Der Hund kann den Mann nicht sehen."
    );

    let de_polar = SentenceAnalysis::read("Kann der Hund den Mann sehen?", &de)
        .expect("reads de polar modal question");
    assert_eq!(
        de_polar
            .realize(&de, &en, &[])
            .expect("de polar modal -> en"),
        "Can the dog see the man?"
    );
    assert_eq!(
        de_polar
            .realize(&de, &de, &[])
            .expect("de polar modal round-trip"),
        "Kann der Hund den Mann sehen?"
    );

    let de_sub =
        SentenceAnalysis::read("Das Haus ist groß, weil der Hund den Mann sehen kann.", &de)
            .expect("reads de subordinate modal");
    assert_eq!(
        de_sub.realize(&de, &en, &[]).expect("de sub modal -> en"),
        "The house is big because the dog can see the man."
    );
    assert_eq!(
        de_sub
            .realize(&de, &de, &[])
            .expect("de sub modal round-trip"),
        "Das Haus ist groß, weil der Hund den Mann sehen kann."
    );

    // 4. German wh-modal question and Russian wh-past-copula question.
    let de_wh_modal = SentenceAnalysis::read("Warum kann der Hund den Mann sehen?", &de)
        .expect("reads de wh-modal question");
    assert_eq!(
        de_wh_modal
            .realize(&de, &en, &[])
            .expect("de wh-modal -> en"),
        "Why can the dog see the man?"
    );
    assert_eq!(
        de_wh_modal
            .realize(&de, &de, &[])
            .expect("de wh-modal round-trip"),
        "Warum kann der Hund den Mann sehen?"
    );

    let ru_wh_past = SentenceAnalysis::read("Почему дом не был большой?", &ru)
        .expect("reads ru wh-past copula question");
    assert_eq!(
        ru_wh_past.realize(&ru, &en, &[]).expect("ru wh-past -> en"),
        "Why was house not big?"
    );
    assert_eq!(
        ru_wh_past.realize(&ru, &de, &[]).expect("ru wh-past -> de"),
        "Warum war Haus nicht groß?"
    );
    assert_eq!(
        ru_wh_past.realize(&ru, &fr, &[]).expect("ru wh-past -> fr"),
        "Pourquoi maison n'était pas grande?"
    );

    // 5. Japanese inflectional potential (`読める`/`読めない`) <-> Russian `мочь`!
    let ru_modal_read =
        SentenceAnalysis::read("Я не могу читать книгу.", &ru).expect("reads ru 1sg neg modal");
    assert_eq!(
        ru_modal_read
            .realize(&ru, &en, &[])
            .expect("ru modal -> en"),
        "I can not read book."
    );
    assert_eq!(
        ru_modal_read
            .realize(&ru, &ja, &[])
            .expect("ru modal -> ja potential"),
        "私が本を読めない。"
    );

    let ja_pot = SentenceAnalysis::read("私は本を読めない。", &ja).expect("reads ja potential neg");
    assert_eq!(
        ja_pot
            .realize(&ja, &ru, &[])
            .expect("ja potential neg -> ru 1sg"),
        "Я не могу читать книгу."
    );
    assert_eq!(
        ja_pot
            .realize(&ja, &en, &[])
            .expect("ja potential neg -> en"),
        "I can not read book."
    );

    // 6. Review-driven edge cases:
    // (a) Literary French standalone `ne` without `pas` preserves negation.
    assert_eq!(
        SentenceAnalysis::read("Le chien ne peut voir la maison.", &fr)
            .expect("reads literary fr ne without pas")
            .realize(&fr, &en, &[])
            .expect("fr sole ne -> en negation"),
        "The dog can not see the house."
    );
    // (b) Fronted prepositional phrase in a German V2 modal clause fills
    // middle-field subject (`der Hund`) and object (`das Haus`).
    assert_eq!(
        SentenceAnalysis::read("Mit dem Mann kann der Hund das Haus sehen.", &de)
            .expect("reads de fronted PP + modal bracket")
            .realize(&de, &en, &[])
            .expect("de fronted modal -> en"),
        "The dog can see the house with the man."
    );
    // (c) Russian gendered past modals & verbs refuse unknown speaker gender
    // (`I could...`, `I saw...`) while resolving explicit noun gender cleanly.
    assert!(
        SentenceAnalysis::read("I could see the house.", &en)
            .expect("reads en I could")
            .realize(&en, &ru, &[])
            .is_err(),
        "must not invent masculine speaker gender for `я` in Russian past modal"
    );
    assert!(
        SentenceAnalysis::read("I saw the house.", &en)
            .expect("reads en I saw")
            .realize(&en, &ru, &[])
            .is_err(),
        "must not invent masculine speaker gender for `я` in Russian past verb"
    );
    assert_eq!(
        SentenceAnalysis::read("The man could see the house.", &en)
            .expect("reads en masc past modal")
            .realize(&en, &ru, &[])
            .expect("en masc past modal -> ru мог"),
        "Человек мог видеть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog could see the house.", &en)
            .expect("reads en fem past modal")
            .realize(&en, &ru, &[])
            .expect("en fem past modal -> ru могла"),
        "Собака могла видеть дом."
    );
    // (d) Subjectless Spanish modal (`Puede ver la casa.`) is refused when
    // targeting a non-null-subject language like English.
    assert!(
        SentenceAnalysis::read("Puede ver la casa.", &es)
            .expect("reads null-subject Spanish modal")
            .realize(&es, &en, &[])
            .is_err(),
        "must refuse subjectless Spanish modal into English rather than emitting `*Can see the house.`"
    );
    // (e) French definite article elision (`l'homme`) in both directions.
    let en_see_man =
        SentenceAnalysis::read("The dog can see the man.", &en).expect("reads en see man");
    assert_eq!(
        en_see_man.realize(&en, &fr, &[]).expect("en -> fr l'homme"),
        "Le chien peut voir l'homme."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien peut voir l'homme.", &fr)
            .expect("reads fr l'homme")
            .realize(&fr, &en, &[])
            .expect("fr l'homme -> en"),
        "The dog can see the man."
    );
    // (f) Spanish personal `a` before definite human direct object (`al hombre`)
    // in both directions, retaining `Obj` in the semantic tree.
    assert_eq!(
        en_see_man
            .realize(&en, &es, &[])
            .expect("en -> es personal a `al hombre`"),
        "El perro puede ver al hombre."
    );
    let es_al_hombre = SentenceAnalysis::read("El perro puede ver al hombre.", &es)
        .expect("reads es personal a `al hombre`");
    assert!(
        es_al_hombre.analysis.words.iter().any(|w| {
            w.lemma.as_deref() == Some("hombre")
                && w.relation.relation == uast_core::UniversalRelation::Obj
        }),
        "Spanish `al hombre` after `ver` must be analyzed as `Obj`, not `Obl`"
    );
    assert_eq!(
        es_al_hombre
            .realize(&es, &en, &[])
            .expect("es al hombre -> en"),
        "The dog can see the man."
    );
    assert_eq!(
        es_al_hombre
            .realize(&es, &fr, &[])
            .expect("es al hombre -> fr l'homme"),
        "Le chien peut voir l'homme."
    );
    assert_eq!(
        es_al_hombre
            .realize(&es, &ru, &[])
            .expect("es al hombre -> ru"),
        "Собака может видеть человека."
    );
}
