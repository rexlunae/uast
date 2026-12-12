use uast_core::LanguageTag;
use uast_natural_language::SentenceAnalysis;

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_seed(text: &str, from: &str, into: &str) -> String {
    let from_tag = tag(from);
    let into_tag = tag(into);
    SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|err| panic!("failed to read {text:?} as {from}: {err}"))
        .realize(&from_tag, &into_tag, &[])
        .unwrap_or_else(|err| panic!("failed to realize {text:?} from {from} into {into}: {err}"))
}

#[test]
fn korean_morphology_negation_past_and_questions_cross_families() {
    let ko = tag("ko");
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let ja = tag("ja");
    let zh = tag("zh");

    // 1. Korean past tense (`-았/었-` vowel harmony + contraction) & polite `-어요`.
    let past_read = SentenceAnalysis::read("아이가 책을 읽었다.", &ko)
        .expect("reads Korean past transitive clause");
    assert_eq!(
        past_read.realize(&ko, &ja, &[]).expect("ko->ja past"),
        "子供が本を読んだ。"
    );

    let past_see = SentenceAnalysis::read("개가 집을 봤다.", &ko)
        .expect("reads Korean contracted past `봤다`");
    assert_eq!(
        past_see.realize(&ko, &en, &[]).expect("ko->en past see"),
        "Dog saw house."
    );
    assert_eq!(
        past_see.realize(&ko, &de, &[]).expect("ko->de past see"),
        "Hund sah Haus."
    );
    assert_eq!(
        past_see.realize(&ko, &ja, &[]).expect("ko->ja past see"),
        "犬が家を見た。"
    );

    // Polite past (`봤어요`) also de-inflects cleanly.
    assert_eq!(
        translate_seed("개가 집을 봤어요.", "ko", "en"),
        "Dog saw house."
    );

    // 2. Korean pre-verbal negation (`안`) & wh-question (`왜 ... -느냐?`).
    let neg_q = SentenceAnalysis::read("왜 아이가 책을 안 읽느냐?", &ko)
        .expect("reads Korean negated wh-question");
    assert_eq!(
        neg_q.realize(&ko, &en, &[]).expect("ko->en neg wh-q"),
        "Why does child not read book?"
    );
    assert_eq!(
        neg_q.realize(&ko, &ru, &[]).expect("ko->ru neg wh-q"),
        "Почему ребёнок не читает книгу?"
    );
    assert_eq!(
        neg_q.realize(&ko, &zh, &[]).expect("ko->zh neg wh-q"),
        "为什么孩子不读书？"
    );

    // 3. Lowering into Korean conjugates present, past, and interrogative.
    assert_eq!(
        translate_seed("The dog saw the house.", "en", "ko"),
        "개 가 집 을 봤다."
    );
    assert_eq!(
        translate_seed("Why does the child not read the book?", "en", "ko"),
        "왜 아이 가 책 을 안 읽느냐?"
    );
}

#[test]
fn portuguese_dutch_polish_and_ukrainian_cross_translate_through_concepts() {
    let pt = tag("pt");
    let nl = tag("nl");
    let pl = tag("pl");
    let uk = tag("uk");
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let zh = tag("zh");

    // 1. Portuguese: one analysis -> EN, NL, PL, UK, RU, ZH.
    let pt_modal = SentenceAnalysis::read("O cão não pode ver a casa.", &pt)
        .expect("reads Portuguese negated modal");
    assert_eq!(
        pt_modal.realize(&pt, &en, &[]).expect("pt->en"),
        "The dog can not see the house."
    );
    assert_eq!(
        pt_modal.realize(&pt, &nl, &[]).expect("pt->nl"),
        "De hond kan het huis niet zien."
    );
    assert_eq!(
        pt_modal.realize(&pt, &pl, &[]).expect("pt->pl"),
        "Pies nie może widzieć dom."
    );
    assert_eq!(
        pt_modal.realize(&pt, &uk, &[]).expect("pt->uk"),
        "Собака не може бачити дім."
    );
    assert_eq!(
        pt_modal.realize(&pt, &ru, &[]).expect("pt->ru"),
        "Собака не может видеть дом."
    );
    assert_eq!(
        pt_modal.realize(&pt, &zh, &[]).expect("pt->zh"),
        "狗不能看房子。"
    );

    // 2. Dutch V2 main clause, V2 modal question, and subordinate clause.
    let nl_q = SentenceAnalysis::read("Waarom kan de hond de man niet zien?", &nl)
        .expect("reads Dutch V2 modal wh-question");
    assert_eq!(
        nl_q.realize(&nl, &en, &[]).expect("nl->en"),
        "Why can the dog not see the man?"
    );
    assert_eq!(
        nl_q.realize(&nl, &de, &[]).expect("nl->de"),
        "Warum kann der Hund den Mann nicht sehen?"
    );
    assert_eq!(
        nl_q.realize(&nl, &uk, &[]).expect("nl->uk"),
        "Чому собака не може бачити чоловіка?"
    );
    assert_eq!(
        translate_seed("The house is big because the dog sees the man.", "en", "nl"),
        "Het huis is groot, omdat de hond de man ziet."
    );

    // 3. Polish overt copula (present & past) and case inflection.
    let pl_past = SentenceAnalysis::read("Książka była duża.", &pl)
        .expect("reads Polish feminine past copular clause");
    assert_eq!(
        pl_past.realize(&pl, &en, &[]).expect("pl->en"),
        "Book was big."
    );
    assert_eq!(
        pl_past.realize(&pl, &uk, &[]).expect("pl->uk"),
        "Книга була велика."
    );
    assert_eq!(
        pl_past.realize(&pl, &ru, &[]).expect("pl->ru"),
        "Книга была большая."
    );

    // 4. Ukrainian zero present copula & overt past copula (`Predicate::Bare`).
    let uk_pres = SentenceAnalysis::read("Дім не великий.", &uk)
        .expect("reads Ukrainian bare negated copular clause");
    assert_eq!(
        uk_pres.realize(&uk, &en, &[]).expect("uk->en"),
        "House is not big."
    );
    assert_eq!(
        uk_pres.realize(&uk, &pt, &[]).expect("uk->pt"),
        "Casa não é grande."
    );
    assert_eq!(
        uk_pres.realize(&uk, &pl, &[]).expect("uk->pl"),
        "Dom nie jest duży."
    );
    assert_eq!(
        translate_seed("The book was not big.", "en", "uk"),
        "Книга не була велика."
    );
}

#[test]
fn turkish_and_hindi_sov_clauses_cross_translate_through_concepts() {
    let tr = tag("tr");
    let hi = tag("hi");
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let uk = tag("uk");
    let zh = tag("zh");

    // 1. Turkish SOV bare copular negation (`değil`) & morphological verbal negation (`görmüyor`).
    let tr_cop = SentenceAnalysis::read("Ev büyük değil.", &tr)
        .expect("reads Turkish negated bare copular clause");
    assert_eq!(
        tr_cop.realize(&tr, &en, &[]).expect("tr->en cop"),
        "House is not big."
    );
    assert_eq!(
        tr_cop.realize(&tr, &hi, &[]).expect("tr->hi cop"),
        "घर बड़ा नहीं है।"
    );
    assert_eq!(
        tr_cop.realize(&tr, &uk, &[]).expect("tr->uk cop"),
        "Дім не великий."
    );

    let tr_wh = SentenceAnalysis::read("Neden köpek evi görmüyor?", &tr)
        .expect("reads Turkish SOV negated wh-question");
    assert_eq!(
        tr_wh.realize(&tr, &en, &[]).expect("tr->en wh"),
        "Why does dog not see house?"
    );
    assert_eq!(
        tr_wh.realize(&tr, &ru, &[]).expect("tr->ru wh"),
        "Почему собака не видит дом?"
    );
    assert_eq!(
        tr_wh.realize(&tr, &de, &[]).expect("tr->de wh"),
        "Warum sieht Hund Haus nicht?"
    );
    assert_eq!(
        tr_wh.realize(&tr, &zh, &[]).expect("tr->zh wh"),
        "为什么狗不看房子？"
    );

    // Lowering into Turkish folds verbal negation (`görmüyor`) and keeps `değil` on adjectives.
    assert_eq!(
        translate_seed("Why does the dog not see the house?", "en", "tr"),
        "Neden köpek evi görmüyor?"
    );
    assert_eq!(
        translate_seed("The house is not big.", "en", "tr"),
        "Ev büyük değil."
    );

    // 2. Hindi Devanagari SOV copular, negated copular, past feminine agreement, and danda `।`.
    let hi_neg = SentenceAnalysis::read("घर बड़ा नहीं है।", &hi)
        .expect("reads Hindi negated copular clause with danda");
    assert_eq!(
        hi_neg.realize(&hi, &en, &[]).expect("hi->en neg"),
        "House is not big."
    );
    assert_eq!(
        hi_neg.realize(&hi, &tr, &[]).expect("hi->tr neg"),
        "Ev büyük değil."
    );
    assert_eq!(
        hi_neg.realize(&hi, &ru, &[]).expect("hi->ru neg"),
        "Дом не большой."
    );

    let hi_past_fem = SentenceAnalysis::read("किताब बड़ी थी।", &hi)
        .expect("reads Hindi feminine past copular clause");
    assert_eq!(
        hi_past_fem.realize(&hi, &en, &[]).expect("hi->en past fem"),
        "Book was big."
    );
    assert_eq!(
        hi_past_fem.realize(&hi, &uk, &[]).expect("hi->uk past fem"),
        "Книга була велика."
    );

    // Lowering into Hindi emits Devanagari danda `।` and gender-agreed copula/adjective.
    assert_eq!(translate_seed("The house is big.", "en", "hi"), "घर बड़ा है।");
    assert_eq!(
        translate_seed("The house is not big.", "en", "hi"),
        "घर बड़ा नहीं है।"
    );
    assert_eq!(
        translate_seed("The book was big.", "en", "hi"),
        "किताब बड़ी थी।"
    );

    // Seeded detection does not let single shared demo words (`casa`, `猫`) in
    // `Catalog::builtin()` hijack multi-word Portuguese or Chinese sentences.
    assert_eq!(
        uast_natural_language::translation::detected_language("O cão não pode ver a casa."),
        Some(tag("pt"))
    );
    assert_eq!(
        uast_natural_language::translation::detected_language("我不喜欢猫。"),
        Some(tag("zh"))
    );
}
