use uast_core::LanguageTag;
use uast_natural_language::SentenceAnalysis;

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn cross_lingual_future_tense_bridges_analytic_and_synthetic_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let nl = tag("nl");
    let fr = tag("fr");
    let es = tag("es");
    let pt = tag("pt");
    let uk = tag("uk");
    let pl = tag("pl");
    let tr = tag("tr");
    let zh = tag("zh");
    let id = tag("id");
    let vi = tag("vi");
    let cs = tag("cs");

    // 1. One English analytic future analysis -> 12 targets across analytic & synthetic families.
    let en_fut = SentenceAnalysis::read("The dog will see the house.", &en)
        .expect("reads English analytic future");
    assert_eq!(
        en_fut.realize(&en, &ru, &[]).expect("en->ru fut"),
        "Собака будет видеть дом."
    );
    assert_eq!(
        en_fut.realize(&en, &de, &[]).expect("en->de fut"),
        "Der Hund wird das Haus sehen."
    );
    assert_eq!(
        en_fut.realize(&en, &nl, &[]).expect("en->nl fut"),
        "De hond zal het huis zien."
    );
    assert_eq!(
        en_fut.realize(&en, &fr, &[]).expect("en->fr fut"),
        "Le chien verra la maison."
    );
    assert_eq!(
        en_fut.realize(&en, &es, &[]).expect("en->es fut"),
        "El perro verá la casa."
    );
    assert_eq!(
        en_fut.realize(&en, &pt, &[]).expect("en->pt fut"),
        "O cão verá a casa."
    );
    assert_eq!(
        en_fut.realize(&en, &uk, &[]).expect("en->uk fut"),
        "Собака буде бачити дім."
    );
    assert_eq!(
        en_fut.realize(&en, &pl, &[]).expect("en->pl fut"),
        "Pies będzie widzieć dom."
    );
    assert_eq!(
        en_fut.realize(&en, &tr, &[]).expect("en->tr fut"),
        "Köpek evi görecek."
    );
    assert_eq!(
        en_fut.realize(&en, &zh, &[]).expect("en->zh fut"),
        "狗会看房子。"
    );
    assert_eq!(
        en_fut.realize(&en, &id, &[]).expect("en->id fut"),
        "Anjing akan melihat rumah."
    );
    assert_eq!(
        en_fut.realize(&en, &vi, &[]).expect("en->vi fut"),
        "Chó sẽ thấy nhà."
    );

    // 2. Synthetic French future -> English, Russian, German, Turkish, Chinese.
    let fr_fut = SentenceAnalysis::read("Le chien verra la maison.", &fr)
        .expect("reads French synthetic future");
    assert_eq!(
        fr_fut.realize(&fr, &en, &[]).expect("fr->en fut"),
        "The dog will see the house."
    );
    assert_eq!(
        fr_fut.realize(&fr, &ru, &[]).expect("fr->ru fut"),
        "Собака будет видеть дом."
    );
    assert_eq!(
        fr_fut.realize(&fr, &de, &[]).expect("fr->de fut"),
        "Der Hund wird das Haus sehen."
    );
    assert_eq!(
        fr_fut.realize(&fr, &tr, &[]).expect("fr->tr fut"),
        "Köpek evi görecek."
    );

    // 3. Negated future across English, Russian, French, Turkish, Chinese.
    let en_neg_fut = SentenceAnalysis::read("The dog will not see the house.", &en)
        .expect("reads English negated future");
    assert_eq!(
        en_neg_fut.realize(&en, &ru, &[]).expect("en->ru neg fut"),
        "Собака не будет видеть дом."
    );
    assert_eq!(
        en_neg_fut.realize(&en, &fr, &[]).expect("en->fr neg fut"),
        "Le chien ne verra pas la maison."
    );
    assert_eq!(
        en_neg_fut.realize(&en, &tr, &[]).expect("en->tr neg fut"),
        "Köpek evi görmeyecek."
    );
    assert_eq!(
        en_neg_fut.realize(&en, &zh, &[]).expect("en->zh neg fut"),
        "狗不会看房子。"
    );

    // 4. Copular future (`will be big` <-> `будет большой` <-> `sera grande` <-> `será grande`).
    let cop_fut = SentenceAnalysis::read("The house will be big.", &en)
        .expect("reads English future copular clause");
    assert_eq!(
        cop_fut.realize(&en, &ru, &[]).expect("en->ru cop fut"),
        "Дом будет большой."
    );
    assert_eq!(
        cop_fut.realize(&en, &uk, &[]).expect("en->uk cop fut"),
        "Дім буде великий."
    );
    assert_eq!(
        cop_fut.realize(&en, &pl, &[]).expect("en->pl cop fut"),
        "Dom będzie duży."
    );
    assert_eq!(
        cop_fut.realize(&en, &cs, &[]).expect("en->cs cop fut"),
        "Dům bude velký."
    );
    assert_eq!(
        cop_fut.realize(&en, &fr, &[]).expect("en->fr cop fut"),
        "La maison sera grande."
    );
    assert_eq!(
        cop_fut.realize(&en, &es, &[]).expect("en->es cop fut"),
        "La casa será grande."
    );
    assert_eq!(
        cop_fut.realize(&en, &pt, &[]).expect("en->pt cop fut"),
        "A casa será grande."
    );

    // Round-trip Russian future copula -> English `will be`.
    let ru_cop_fut =
        SentenceAnalysis::read("Дом будет большой.", &ru).expect("reads Russian future copula");
    assert_eq!(
        ru_cop_fut.realize(&ru, &en, &[]).expect("ru->en cop fut"),
        "House will be big."
    );
}

#[test]
fn possessive_determiners_agree_across_genders_cases_and_families() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let pt = tag("pt");
    let nl = tag("nl");
    let pl = tag("pl");
    let uk = tag("uk");
    let cs = tag("cs");
    let sv = tag("sv");
    let fi = tag("fi");
    let tr = tag("tr");
    let hi = tag("hi");
    let zh = tag("zh");

    let my_house = SentenceAnalysis::read("My house is big.", &en).expect("reads My house is big.");
    assert_eq!(
        my_house.realize(&en, &ru, &[]).expect("->ru"),
        "Мой дом большой."
    );
    assert_eq!(
        my_house.realize(&en, &de, &[]).expect("->de"),
        "Mein Haus ist groß."
    );
    assert_eq!(
        my_house.realize(&en, &fr, &[]).expect("->fr"),
        "Ma maison est grande."
    );
    assert_eq!(
        my_house.realize(&en, &es, &[]).expect("->es"),
        "Mi casa es grande."
    );
    assert_eq!(
        my_house.realize(&en, &pt, &[]).expect("->pt"),
        "Minha casa é grande."
    );
    assert_eq!(
        my_house.realize(&en, &nl, &[]).expect("->nl"),
        "Mijn huis is groot."
    );
    assert_eq!(
        my_house.realize(&en, &pl, &[]).expect("->pl"),
        "Mój dom jest duży."
    );
    assert_eq!(
        my_house.realize(&en, &uk, &[]).expect("->uk"),
        "Мій дім великий."
    );
    assert_eq!(
        my_house.realize(&en, &cs, &[]).expect("->cs"),
        "Můj dům je velký."
    );
    assert_eq!(
        my_house.realize(&en, &sv, &[]).expect("->sv"),
        "Mitt hus är stort."
    );
    assert_eq!(
        my_house.realize(&en, &fi, &[]).expect("->fi"),
        "Minun talo on suuri."
    );
    assert_eq!(
        my_house.realize(&en, &tr, &[]).expect("->tr"),
        "Benim ev büyük."
    );
    assert_eq!(
        my_house.realize(&en, &hi, &[]).expect("->hi"),
        "मेरा घर बड़ा है।"
    );
    assert_eq!(
        my_house.realize(&en, &zh, &[]).expect("->zh"),
        "我的房子是大。"
    );

    // Feminine agreement on possessive determiner + adjective + past copula.
    let my_book = SentenceAnalysis::read("My book was big.", &en).expect("reads My book was big.");
    assert_eq!(
        my_book.realize(&en, &ru, &[]).expect("->ru fem"),
        "Моя книга была большая."
    );
    assert_eq!(
        my_book.realize(&en, &uk, &[]).expect("->uk fem"),
        "Моя книга була велика."
    );
    assert_eq!(
        my_book.realize(&en, &pl, &[]).expect("->pl fem"),
        "Moja książka była duża."
    );
    assert_eq!(
        my_book.realize(&en, &hi, &[]).expect("->hi fem"),
        "मेरी किताब बड़ी थी।"
    );
}

#[test]
fn wave2_world_languages_cross_translate_through_shared_concepts() {
    let sv = tag("sv");
    let vi = tag("vi");
    let el = tag("el");
    let cs = tag("cs");
    let fi = tag("fi");
    let fa = tag("fa");
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let tr = tag("tr");
    let hi = tag("hi");
    let ar = tag("ar");

    // 1. Swedish V2 + morphological definite suffixes (`Huset` -> `the house`, `hunden` -> `the dog`).
    let sv_def =
        SentenceAnalysis::read("Huset är stort.", &sv).expect("reads Swedish suffixed definite");
    assert_eq!(
        sv_def.realize(&sv, &en, &[]).expect("sv->en def"),
        "The house is big."
    );
    assert_eq!(
        sv_def.realize(&sv, &de, &[]).expect("sv->de def"),
        "Das Haus ist groß."
    );
    assert_eq!(
        sv_def.realize(&sv, &fr, &[]).expect("sv->fr def"),
        "La maison est grande."
    );
    assert_eq!(
        sv_def.realize(&sv, &ru, &[]).expect("sv->ru def"),
        "Дом большой."
    );
    // Reverse direction: English analytic definite article -> Swedish suffixed
    // definite noun (`Huset`, `hunden`) and Swedish copular negation (`inte`).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &sv, &[])
            .expect("en->sv def"),
        "Huset är stort."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &sv, &[])
            .expect("en->sv neg cop"),
        "Huset är inte stort."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &sv, &[])
            .expect("en->sv fut def"),
        "Hunden ska se huset."
    );

    // 2. Vietnamese isolating SVO (`không` negation + `sẽ` future).
    let vi_neg = SentenceAnalysis::read("Nhà không lớn.", &vi).expect("reads Vietnamese negation");
    assert_eq!(
        vi_neg.realize(&vi, &en, &[]).expect("vi->en"),
        "House is not big."
    );
    assert_eq!(
        vi_neg.realize(&vi, &tag("zh"), &[]).expect("vi->zh"),
        "房子不是大。"
    );
    assert_eq!(
        vi_neg.realize(&vi, &tr, &[]).expect("vi->tr"),
        "Ev büyük değil."
    );

    // 3. Modern Greek SVO with articles & case (`Το σπίτι δεν είναι μεγάλο.`).
    let el_neg = SentenceAnalysis::read("Το σπίτι δεν είναι μεγάλο.", &el)
        .expect("reads Greek negated copular clause");
    assert_eq!(
        el_neg.realize(&el, &en, &[]).expect("el->en"),
        "The house is not big."
    );
    assert_eq!(
        el_neg.realize(&el, &de, &[]).expect("el->de"),
        "Das Haus ist nicht groß."
    );
    assert_eq!(
        el_neg.realize(&el, &ru, &[]).expect("el->ru"),
        "Дом не большой."
    );

    // 4. Czech West Slavic future copula & modal.
    let cs_fut = SentenceAnalysis::read("Dům bude velký.", &cs).expect("reads Czech future copula");
    assert_eq!(
        cs_fut.realize(&cs, &en, &[]).expect("cs->en"),
        "House will be big."
    );
    assert_eq!(
        cs_fut.realize(&cs, &ru, &[]).expect("cs->ru"),
        "Дом будет большой."
    );

    // 5. Finnish Uralic modal + accusative object (`Koira voi nähdä talon.`).
    let fi_mod =
        SentenceAnalysis::read("Koira voi nähdä talon.", &fi).expect("reads Finnish modal clause");
    assert_eq!(
        fi_mod.realize(&fi, &en, &[]).expect("fi->en"),
        "Dog can see house."
    );
    assert_eq!(
        fi_mod.realize(&fi, &ru, &[]).expect("fi->ru"),
        "Собака может видеть дом."
    );
    assert_eq!(
        fi_mod.realize(&fi, &de, &[]).expect("fi->de"),
        "Hund kann Haus sehen."
    );

    // 6. Persian (Farsi) SOV copular & verbal negation with `؟`.
    let fa_cop =
        SentenceAnalysis::read("خانه بزرگ نیست.", &fa).expect("reads Persian negated copular");
    assert_eq!(
        fa_cop.realize(&fa, &en, &[]).expect("fa->en cop"),
        "House is not big."
    );
    assert_eq!(
        fa_cop.realize(&fa, &ru, &[]).expect("fa->ru cop"),
        "Дом не большой."
    );
    assert_eq!(
        fa_cop.realize(&fa, &tr, &[]).expect("fa->tr cop"),
        "Ev büyük değil."
    );
    assert_eq!(
        fa_cop.realize(&fa, &hi, &[]).expect("fa->hi cop"),
        "घर बड़ा नहीं है।"
    );

    let fa_wh = SentenceAnalysis::read("چرا سگ خانه نمی‌بیند؟", &fa)
        .expect("reads Persian SOV negated wh-question");
    assert_eq!(
        fa_wh.realize(&fa, &en, &[]).expect("fa->en wh"),
        "Why does dog not see house?"
    );
    assert_eq!(
        fa_wh.realize(&fa, &ru, &[]).expect("fa->ru wh"),
        "Почему собака не видит дом?"
    );
    assert_eq!(
        fa_wh.realize(&fa, &ar, &[]).expect("fa->ar wh"),
        "لماذا لا يرى كلب بيت؟"
    );
    // Lowering into Persian folds negation into `نیست` and `نمی‌بیند`.
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &fa, &[])
            .expect("en->fa cop neg"),
        "خانه بزرگ نیست."
    );
    assert_eq!(
        SentenceAnalysis::read("Why does the dog not see the house?", &en)
            .unwrap()
            .realize(&en, &fa, &[])
            .expect("en->fa wh neg"),
        "چرا سگ خانه نمی‌بیند؟"
    );
}

#[test]
fn milestone12_review_regressions_future_questions_copulas_vietnamese_and_errors() {
    let en = tag("en");
    let es = tag("es");
    let fr = tag("fr");
    let pt = tag("pt");
    let de = tag("de");
    let nl = tag("nl");
    let ru = tag("ru");
    let vi = tag("vi");
    let fa = tag("fa");

    // 1. Targets without a future construction refuse rather than silently dropping `Tense=Fut`.
    let en_fut =
        SentenceAnalysis::read("The dog will see the house.", &en).expect("reads English future");
    assert!(
        en_fut.realize(&en, &fa, &[]).is_err(),
        "Persian seed lacks future forms and must refuse rather than emit present tense"
    );

    // 2. First-person future agrees in person (`Yo veré`, `Je verrai`, `Eu verei`).
    let en_1sg_fut =
        SentenceAnalysis::read("I will see the house.", &en).expect("reads 1sg future");
    assert_eq!(
        en_1sg_fut.realize(&en, &es, &[]).expect("en->es 1sg fut"),
        "Yo veré la casa."
    );
    assert_eq!(
        en_1sg_fut.realize(&en, &fr, &[]).expect("en->fr 1sg fut"),
        "Je verrai la maison."
    );
    assert_eq!(
        en_1sg_fut.realize(&en, &pt, &[]).expect("en->pt 1sg fut"),
        "Eu verei a casa."
    );

    // 3. Vietnamese bare future adjective (`Nhà sẽ lớn.`) inserts copula in verbal targets.
    let vi_fut_adj =
        SentenceAnalysis::read("Nhà sẽ lớn.", &vi).expect("reads Vietnamese future adj");
    assert_eq!(
        vi_fut_adj.realize(&vi, &en, &[]).expect("vi->en fut adj"),
        "House will be big."
    );
    assert_eq!(
        vi_fut_adj.realize(&vi, &ru, &[]).expect("vi->ru fut adj"),
        "Дом будет большой."
    );

    // 4. German and Dutch copular futures realize infinitive copula after predicate (`groß sein`, `groot zijn`).
    let cop_fut = SentenceAnalysis::read("The house will be big.", &en)
        .expect("reads English copular future");
    assert_eq!(
        cop_fut.realize(&en, &de, &[]).expect("en->de cop fut"),
        "Das Haus wird groß sein."
    );
    assert_eq!(
        cop_fut.realize(&en, &nl, &[]).expect("en->nl cop fut"),
        "Het huis zal groot zijn."
    );

    // 5 & 6. English copular future questions parse (`Will the house be big?`) and
    // realize with `will` fronted and `be` after the subject (`¿La casa será grande?` -> `Will the house be big?`).
    let en_fut_q = SentenceAnalysis::read("Will the house be big?", &en)
        .expect("reads English copular future question");
    assert_eq!(
        en_fut_q.realize(&en, &ru, &[]).expect("en->ru cop fut q"),
        "Дом будет большой?"
    );
    assert_eq!(
        en_fut_q.realize(&en, &es, &[]).expect("en->es cop fut q"),
        "La casa será grande?"
    );
    let es_fut_q = SentenceAnalysis::read("La casa será grande?", &es)
        .expect("reads Spanish future polar question");
    assert_eq!(
        es_fut_q.realize(&es, &en, &[]).expect("es->en cop fut q"),
        "Will the house be big?"
    );

    // 7. Vietnamese future negation orders `sẽ không` in both analysis and realization.
    let vi_neg_fut = SentenceAnalysis::read("Tôi sẽ không đọc sách.", &vi)
        .expect("reads Vietnamese `sẽ không` future negation");
    assert_eq!(
        vi_neg_fut.realize(&vi, &en, &[]).expect("vi->en neg fut"),
        "I will not read book."
    );
    assert_eq!(
        SentenceAnalysis::read("I will not read the book.", &en)
            .expect("reads English 1sg neg future")
            .realize(&en, &vi, &[])
            .expect("en->vi neg fut"),
        "Tôi sẽ không đọc sách."
    );
}
