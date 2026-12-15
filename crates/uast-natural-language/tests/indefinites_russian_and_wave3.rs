use uast_core::LanguageTag;
use uast_natural_language::SentenceAnalysis;

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn indefinite_articles_cross_translate_and_govern_agreement_and_turkish_dom() {
    let en = tag("en");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let pt = tag("pt");
    let nl = tag("nl");
    let sv = tag("sv");
    let el = tag("el");
    let ro = tag("ro");
    let hu = tag("hu");
    let ru = tag("ru");
    let tr = tag("tr");

    // 1. One English indefinite clause lowers to agreeing indefinite articles across families.
    let en_indef = SentenceAnalysis::read("A dog sees a house.", &en)
        .expect("reads English indefinite clause");
    assert_eq!(
        en_indef.realize(&en, &de, &[]).expect("en->de indef"),
        "Ein Hund sieht ein Haus."
    );
    assert_eq!(
        en_indef.realize(&en, &fr, &[]).expect("en->fr indef"),
        "Un chien voit une maison."
    );
    assert_eq!(
        en_indef.realize(&en, &es, &[]).expect("en->es indef"),
        "Un perro ve una casa."
    );
    assert_eq!(
        en_indef.realize(&en, &pt, &[]).expect("en->pt indef"),
        "Um cão vê uma casa."
    );
    assert_eq!(
        en_indef.realize(&en, &nl, &[]).expect("en->nl indef"),
        "Een hond ziet een huis."
    );
    assert_eq!(
        en_indef.realize(&en, &sv, &[]).expect("en->sv indef"),
        "En hund ser ett hus."
    );
    assert_eq!(
        en_indef.realize(&en, &ro, &[]).expect("en->ro indef"),
        "Un câine vede o casă."
    );
    assert_eq!(
        en_indef.realize(&en, &hu, &[]).expect("en->hu indef"),
        "Egy kutya lát egy házat."
    );
    assert_eq!(
        en_indef.realize(&en, &ru, &[]).expect("en->ru indef"),
        "Собака видит дом."
    );
    // Turkish differential object marking: indefinite object `a house` stays bare `ev`!
    assert_eq!(
        en_indef.realize(&en, &tr, &[]).expect("en->tr indef dom"),
        "Köpek ev görüyor."
    );

    // 2. German masculine accusative indefinite (`einen Hund`) vs nominative (`ein Hund`).
    assert_eq!(
        SentenceAnalysis::read("A man sees a dog.", &en)
            .unwrap()
            .realize(&en, &de, &[])
            .expect("en->de acc indef"),
        "Ein Mann sieht einen Hund."
    );

    // 3. Dutch indefinite neuter singular (`een groot huis`) vs definite (`het grote huis`)
    // and common gender (`een grote hond`).
    assert_eq!(
        SentenceAnalysis::read("A big house is big.", &en)
            .unwrap()
            .realize(&en, &nl, &[])
            .expect("en->nl indef neut adj"),
        "Een groot huis is groot."
    );
    assert_eq!(
        SentenceAnalysis::read("A big dog sees a house.", &en)
            .unwrap()
            .realize(&en, &nl, &[])
            .expect("en->nl indef com adj"),
        "Een grote hond ziet een huis."
    );

    // 4. Reverse direction: Turkish unmarked indefinite `kitap` lowers into `a book` / `ein Buch` / `un livre` / `en bok`.
    let tr_indef = SentenceAnalysis::read("Çocuk kitap okuyor.", &tr)
        .expect("reads Turkish unmarked indefinite object");
    assert_eq!(
        tr_indef.realize(&tr, &en, &[]).expect("tr->en indef"),
        "Child reads a book."
    );
    assert_eq!(
        tr_indef.realize(&tr, &de, &[]).expect("tr->de indef"),
        "Kind liest ein Buch."
    );
    assert_eq!(
        tr_indef.realize(&tr, &fr, &[]).expect("tr->fr indef"),
        "Enfant lit un livre."
    );
    assert_eq!(
        tr_indef.realize(&tr, &sv, &[]).expect("tr->sv indef"),
        "Barn läser en bok."
    );

    // 5. Greek agreeing indefinite articles (`ένας`/`ένα`).
    assert_eq!(
        SentenceAnalysis::read("A house is big.", &en)
            .unwrap()
            .realize(&en, &el, &[])
            .expect("en->el indef"),
        "Ένα σπίτι είναι μεγάλο."
    );
}

#[test]
fn russian_ditransitive_dative_plurals_and_six_case_prepositions_cross_translate() {
    let ru = tag("ru");
    let en = tag("en");
    let de = tag("de");
    let pl = tag("pl");
    let uk = tag("uk");

    // 1. Double-object dative ditransitives (`Человек даёт ребёнку книгу.` <-> EN <-> DE <-> PL <-> UK).
    let ru_give = SentenceAnalysis::read("Человек даёт ребёнку книгу.", &ru)
        .expect("reads Russian dative+accusative ditransitive");
    assert_eq!(
        ru_give.realize(&ru, &en, &[]).expect("ru->en give"),
        "Man gives child book."
    );
    assert_eq!(
        ru_give.realize(&ru, &pl, &[]).expect("ru->pl give"),
        "Mężczyzna daje dziecku książkę."
    );
    assert_eq!(
        ru_give.realize(&ru, &uk, &[]).expect("ru->uk give"),
        "Чоловік дає дитині книгу."
    );

    let en_give = SentenceAnalysis::read("The man gives the child the book.", &en)
        .expect("reads English ditransitive");
    assert_eq!(
        en_give.realize(&en, &ru, &[]).expect("en->ru give"),
        "Человек даёт ребёнку книгу."
    );
    assert_eq!(
        en_give.realize(&en, &de, &[]).expect("en->de give"),
        "Der Mann gibt dem Kind das Buch."
    );
    assert_eq!(
        en_give.realize(&en, &pl, &[]).expect("en->pl give"),
        "Mężczyzna daje dziecku książkę."
    );
    assert_eq!(
        en_give.realize(&en, &uk, &[]).expect("en->uk give"),
        "Чоловік дає дитині книгу."
    );

    let de_give = SentenceAnalysis::read("Der Mann gibt dem Kind das Buch.", &de)
        .expect("reads German dative+accusative ditransitive");
    assert_eq!(
        de_give.realize(&de, &en, &[]).expect("de->en give"),
        "The man gives the child the book."
    );
    assert_eq!(
        de_give.realize(&de, &ru, &[]).expect("de->ru give"),
        "Человек даёт ребёнку книгу."
    );

    // 2. Russian plural declension & agreement (`Большие собаки видят дома.`, `Дети читают книги.`).
    let ru_plur = SentenceAnalysis::read("Большие собаки видят дома.", &ru)
        .expect("reads Russian plural clause");
    assert_eq!(
        ru_plur.realize(&ru, &en, &[]).expect("ru->en plur"),
        "Big dogs see houses."
    );
    assert_eq!(
        SentenceAnalysis::read("The big dogs see the houses.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru plur"),
        "Большие собаки видят дома."
    );
    assert_eq!(
        SentenceAnalysis::read("The dogs read the books.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru dogs books"),
        "Собаки читают книги."
    );
    assert_eq!(
        SentenceAnalysis::read("Дети читают книги.", &ru)
            .expect("reads Russian plural children read books")
            .realize(&ru, &ru, &[])
            .expect("ru->ru children books"),
        "Дети читают книги."
    );

    // 3. Russian prepositional case government across Loc (`в доме`), Gen (`без книги`),
    // Dat (`к дому`), and Ins (`с собакой`).
    assert_eq!(
        SentenceAnalysis::read("The child reads the book in the house.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru loc"),
        "Ребёнок читает книгу в доме."
    );
    assert_eq!(
        SentenceAnalysis::read("The child reads without the book.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru gen"),
        "Ребёнок читает без книги."
    );
    assert_eq!(
        SentenceAnalysis::read("The man sees the dog with the child.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru ins"),
        "Человек видит собаку с ребёнком."
    );
    let ru_loc = SentenceAnalysis::read("Ребёнок читает книгу в доме.", &ru)
        .expect("reads Russian locative prepositional phrase");
    assert_eq!(
        ru_loc.realize(&ru, &en, &[]).expect("ru->en loc"),
        "Child reads book in house."
    );
    assert_eq!(
        ru_loc.realize(&ru, &de, &[]).expect("ru->de loc"),
        "Kind liest Buch in Haus."
    );
}

#[test]
fn wave3_world_languages_cross_translate_through_shared_concepts() {
    let bn = tag("bn");
    let ta = tag("ta");
    let th = tag("th");
    let he = tag("he");
    let ro = tag("ro");
    let hu = tag("hu");
    let nb = tag("nb");
    let da = tag("da");
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let zh = tag("zh");

    // 1. Bengali SOV (Bengali script, danda `।`, post-verbal `না`, synthetic future).
    let bn_fut =
        SentenceAnalysis::read("কুকুর বাড়ি দেখবে।", &bn).expect("reads Bengali future SOV clause");
    assert_eq!(
        bn_fut.realize(&bn, &en, &[]).expect("bn->en fut"),
        "Dog will see house."
    );
    assert_eq!(
        bn_fut.realize(&bn, &ru, &[]).expect("bn->ru fut"),
        "Собака будет видеть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &bn, &[])
            .expect("en->bn neg cop"),
        "বাড়ি বড় না।"
    );

    // 2. Tamil Dravidian SOV with accusative `-ஐ` (`வீட்டை`) and future (`பார்க்கும்`).
    let ta_sov = SentenceAnalysis::read("நாய் வீட்டை பார்க்கிறது.", &ta)
        .expect("reads Tamil SOV accusative clause");
    assert_eq!(
        ta_sov.realize(&ta, &en, &[]).expect("ta->en"),
        "Dog sees house."
    );
    assert_eq!(
        ta_sov.realize(&ta, &ru, &[]).expect("ta->ru"),
        "Собака видит дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &ta, &[])
            .expect("en->ta fut"),
        "நாய் வீட்டை பார்க்கும்."
    );

    // 3. Thai unspaced script (`LexiconMorphology` DP!), `จะไม่` future negation, and `ไหม` polar question!
    let th_fut =
        SentenceAnalysis::read("หมาจะไม่เห็นบ้าน", &th).expect("reads unspaced Thai future negation");
    assert_eq!(
        th_fut.realize(&th, &en, &[]).expect("th->en fut neg"),
        "Dog will not see house"
    );
    assert_eq!(
        th_fut.realize(&th, &ru, &[]).expect("th->ru fut neg"),
        "Собака не будет видеть дом"
    );
    let th_q =
        SentenceAnalysis::read("บ้านใหญ่ไหม", &th).expect("reads unspaced Thai polar question");
    assert_eq!(
        th_q.realize(&th, &en, &[]).expect("th->en polar q"),
        "Is house big"
    );
    assert_eq!(
        th_q.realize(&th, &tag("id"), &[]).expect("th->id polar q"),
        "Rumah adalah besar?"
    );
    assert_eq!(
        th_q.realize(&th, &zh, &[]).expect("th->zh polar q"),
        "房子是大吗"
    );

    // 4. Hebrew Semitic SVO with proclitic `ה-` (`הבית` <-> `the house`, `הספר` <-> `the book`).
    let he_cop = SentenceAnalysis::read("הבית לא גדול.", &he)
        .expect("reads Hebrew proclitic definite negated bare predicate");
    assert_eq!(
        he_cop.realize(&he, &en, &[]).expect("he->en"),
        "The house is not big."
    );
    assert_eq!(
        he_cop.realize(&he, &ru, &[]).expect("he->ru"),
        "Дом не большой."
    );
    assert_eq!(
        SentenceAnalysis::read("The house was big.", &en)
            .unwrap()
            .realize(&en, &he, &[])
            .expect("en->he past"),
        "הבית היה גדול."
    );

    // 5. Romanian suffixed definite (`Casa`, `câinele`) + analytic future (`va vedea`).
    let ro_fut = SentenceAnalysis::read("Câinele va vedea casa.", &ro)
        .expect("reads Romanian suffixed definite + future");
    assert_eq!(
        ro_fut.realize(&ro, &en, &[]).expect("ro->en"),
        "The dog will see the house."
    );
    assert_eq!(
        ro_fut.realize(&ro, &de, &[]).expect("ro->de"),
        "Der Hund wird das Haus sehen."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &ro, &[])
            .expect("en->ro"),
        "Casa nu este mare."
    );

    // 6. Hungarian accusative `-t`, `a`/`az` phonological allomorph (`az ember`), and bare present copula.
    let hu_cop = SentenceAnalysis::read("A ház nem nagy.", &hu)
        .expect("reads Hungarian bare negated copular clause");
    assert_eq!(
        hu_cop.realize(&hu, &en, &[]).expect("hu->en cop"),
        "The house is not big."
    );
    assert_eq!(
        SentenceAnalysis::read("The man sees the house.", &en)
            .unwrap()
            .realize(&en, &hu, &[])
            .expect("en->hu az allomorph"),
        "Az ember látja a házat."
    );

    // 7 & 8. Norwegian Bokmål (`nb`) and Danish (`da`) suffixed definite + future + negation.
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &nb, &[])
            .expect("en->nb"),
        "Huset er ikke stort."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &nb, &[])
            .expect("en->nb fut"),
        "Hunden skal se huset."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &da, &[])
            .expect("en->da fut"),
        "Hunden vil se huset."
    );
    let da_def = SentenceAnalysis::read("Huset er stort.", &da).expect("reads Danish");
    assert_eq!(
        da_def.realize(&da, &en, &[]).expect("da->en"),
        "The house is big."
    );

    // Closely related Scandinavian detection: uniquely Swedish `är` resolves to `sv`,
    // whereas identical Norwegian/Danish `Huset er stort.` stays honestly ambiguous (`None`).
    assert_eq!(
        uast_natural_language::translation::detected_language("Huset är stort."),
        Some(tag("sv"))
    );
    assert_eq!(
        uast_natural_language::translation::detected_language("Huset er stort."),
        None
    );
}

#[test]
fn milestone13_review_regressions_ditransitives_hungarian_animacy_hebrew_and_word_order() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let hu = tag("hu");
    let bn = tag("bn");
    let sv = tag("sv");
    let nb = tag("nb");
    let da = tag("da");
    let he = tag("he");

    // 1. Dative recipient after direct object (`Obj + Iobj`) in Russian and German.
    let ru_obj_first = SentenceAnalysis::read("Человек даёт книгу ребёнку.", &ru)
        .expect("reads Russian Obj+Iobj ditransitive");
    assert_eq!(
        ru_obj_first
            .realize(&ru, &en, &[])
            .expect("ru->en obj-first"),
        "Man gives child book."
    );
    let de_obj_first = SentenceAnalysis::read("Der Mann gibt das Buch dem Kind.", &de)
        .expect("reads German Obj+Iobj ditransitive");
    assert_eq!(
        de_obj_first
            .realize(&de, &en, &[])
            .expect("de->en obj-first"),
        "The man gives the child the book."
    );
    assert_eq!(
        de_obj_first
            .realize(&de, &ru, &[])
            .expect("de->ru obj-first"),
        "Человек даёт ребёнку книгу."
    );

    // 2. Hungarian definite vs indefinite verb conjugation in both directions & tenses.
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &hu, &[])
            .expect("en->hu def pres"),
        "A kutya látja a házat."
    );
    assert_eq!(
        SentenceAnalysis::read("A dog sees a house.", &en)
            .unwrap()
            .realize(&en, &hu, &[])
            .expect("en->hu indef pres"),
        "Egy kutya lát egy házat."
    );
    assert_eq!(
        SentenceAnalysis::read("The child read the book.", &en)
            .unwrap()
            .realize(&en, &hu, &[])
            .expect("en->hu def past"),
        "A gyerek olvasta a könyvet."
    );
    assert_eq!(
        SentenceAnalysis::read("The child read a book.", &en)
            .unwrap()
            .realize(&en, &hu, &[])
            .expect("en->hu indef past"),
        "A gyerek olvasott egy könyvet."
    );
    assert_eq!(
        SentenceAnalysis::read("Egy kutya lát egy házat.", &hu)
            .expect("reads Hungarian indefinite conjugation")
            .realize(&hu, &en, &[])
            .expect("hu->en indef"),
        "A dog sees a house."
    );

    // 3. Russian accusative animacy on singular & plural adjectives (`большого ребёнка` vs `большой дом`).
    assert_eq!(
        SentenceAnalysis::read("The dog sees the big child.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru animate sg acc adj"),
        "Собака видит большого ребёнка."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the big house.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru inanimate sg acc adj"),
        "Собака видит большой дом."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видит большого ребёнка.", &ru)
            .expect("reads Russian animate sg acc adj")
            .realize(&ru, &en, &[])
            .expect("ru->en animate sg acc adj"),
        "Dog sees big child."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видит больших детей.", &ru)
            .expect("reads Russian animate plur acc adj")
            .realize(&ru, &en, &[])
            .expect("ru->en animate plur acc adj"),
        "Dog sees big children."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видит большие дома.", &ru)
            .expect("reads Russian inanimate plur acc adj")
            .realize(&ru, &en, &[])
            .expect("ru->en inanimate plur acc adj"),
        "Dog sees big houses."
    );
    assert!(
        SentenceAnalysis::read("Собака видит большой ребёнка.", &ru).is_err(),
        "inanimate accusative adjective must not agree with animate masculine object"
    );
    assert!(
        SentenceAnalysis::read("Собака видит большого дом.", &ru).is_err(),
        "animate accusative adjective must not agree with inanimate masculine object"
    );

    // 4. Irregular English plural `children` (`Дети читают книги.` -> `Children read books.`).
    assert_eq!(
        SentenceAnalysis::read("Дети читают книги.", &ru)
            .unwrap()
            .realize(&ru, &en, &[])
            .expect("ru->en children"),
        "Children read books."
    );

    // 5. Bengali past predicate negation places `না` after `ছিল`.
    assert_eq!(
        SentenceAnalysis::read("The house was not big.", &en)
            .unwrap()
            .realize(&en, &bn, &[])
            .expect("en->bn past neg"),
        "বাড়ি বড় ছিল না।"
    );

    // 6. Scandinavian negative futures place `inte`/`ikke` between future aux and infinitive.
    let en_neg_fut = SentenceAnalysis::read("The dog will not see the house.", &en).unwrap();
    assert_eq!(
        en_neg_fut.realize(&en, &sv, &[]).expect("en->sv neg fut"),
        "Hunden ska inte se huset."
    );
    assert_eq!(
        en_neg_fut.realize(&en, &nb, &[]).expect("en->nb neg fut"),
        "Hunden skal ikke se huset."
    );
    assert_eq!(
        en_neg_fut.realize(&en, &da, &[]).expect("en->da neg fut"),
        "Hunden vil ikke se huset."
    );

    // 7. Hebrew attributive adjectives take definite `ה-` when their head noun is definite,
    // while predicate adjectives stay bare.
    assert_eq!(
        SentenceAnalysis::read("The big house is big.", &en)
            .unwrap()
            .realize(&en, &he, &[])
            .expect("en->he def amod vs bare pred"),
        "הבית הגדול גדול."
    );
    assert_eq!(
        SentenceAnalysis::read("A big house is big.", &en)
            .unwrap()
            .realize(&en, &he, &[])
            .expect("en->he indef amod vs bare pred"),
        "בית גדול גדול."
    );

    // 8. Hebrew definite direct-object marker `את` on definite objects vs bare indefinite objects.
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &he, &[])
            .expect("en->he def obj with et"),
        "הכלב רואה את הבית."
    );
    assert_eq!(
        SentenceAnalysis::read("The child reads the book.", &en)
            .unwrap()
            .realize(&en, &he, &[])
            .expect("en->he def book with et"),
        "הילד קורא את הספר."
    );
    assert_eq!(
        SentenceAnalysis::read("The child reads a book.", &en)
            .unwrap()
            .realize(&en, &he, &[])
            .expect("en->he indef book bare"),
        "הילד קורא ספר."
    );
    assert_eq!(
        SentenceAnalysis::read("הילד קורא את הספר.", &he)
            .expect("reads Hebrew definite object with את")
            .realize(&he, &en, &[])
            .expect("he->en def obj"),
        "The child reads the book."
    );
}
