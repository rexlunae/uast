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
        "Pies nie może widzieć domu."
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
        "Why does dog not see the house?"
    );
    assert_eq!(
        tr_wh.realize(&tr, &ru, &[]).expect("tr->ru wh"),
        "Почему собака не видит дом?"
    );
    assert_eq!(
        tr_wh.realize(&tr, &de, &[]).expect("tr->de wh"),
        "Warum sieht Hund das Haus nicht?"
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

#[test]
fn milestone11_review_regressions_across_sov_korean_dutch_portuguese_and_polish() {
    let ko = tag("ko");
    let ja = tag("ja");
    let en = tag("en");
    let ru = tag("ru");
    let nl = tag("nl");
    let pt = tag("pt");
    let pl = tag("pl");
    let tr = tag("tr");
    let hi = tag("hi");

    // 1. SOV prenominal object adjectives attach to the object, not the subject
    // (`Çocuk büyük kitabı okuyor.` -> big modifies book; Hindi `बच्चा बड़ी किताब पढ़ता है।`
    // agrees feminine `बड़ी` with `किताब`, not masculine `बच्चा`).
    let tr_obj_adj = SentenceAnalysis::read("Çocuk büyük kitabı okuyor.", &tr)
        .expect("reads Turkish SOV with object adjective");
    let big_word = tr_obj_adj
        .analysis
        .words
        .iter()
        .find(|w| w.form == "büyük")
        .expect("büyük word");
    let book_idx = tr_obj_adj
        .analysis
        .words
        .iter()
        .position(|w| w.form == "kitabı")
        .expect("kitabı word");
    assert_eq!(big_word.head, Some(book_idx));
    assert_eq!(
        tr_obj_adj.realize(&tr, &en, &[]).expect("tr->en obj adj"),
        "Child reads the big book."
    );
    let hi_obj_adj = SentenceAnalysis::read("बच्चा बड़ी किताब पढ़ता है।", &hi)
        .expect("reads Hindi SOV with feminine object adjective");
    assert_eq!(
        hi_obj_adj.realize(&hi, &en, &[]).expect("hi->en obj adj"),
        "Child reads big book."
    );

    // 2. Korean descriptive adjective predicates (`집이 컸다.`, `집이 크다.`, `집이 안 크다.`)
    // parse without an overt copula and carry tense into copular targets.
    let ko_past_adj =
        SentenceAnalysis::read("집이 컸다.", &ko).expect("reads Korean past adjective predicate");
    assert_eq!(
        ko_past_adj.realize(&ko, &en, &[]).expect("ko->en past adj"),
        "House was big."
    );
    assert_eq!(
        ko_past_adj.realize(&ko, &ru, &[]).expect("ko->ru past adj"),
        "Дом был большой."
    );
    assert_eq!(
        translate_seed("The house was big.", "en", "ko"),
        "집 이 컸다."
    );
    assert_eq!(
        translate_seed("The house is not big.", "en", "ko"),
        "집 이 안 크다."
    );

    // 3. Hindi habitual clauses (`बच्चा किताब पढ़ता है।`, `बच्चा घर देखता था।`)
    // drop `होना` when leaving Hindi and insert it when lowering into Hindi.
    let hi_hab =
        SentenceAnalysis::read("बच्चा किताब पढ़ता है।", &hi).expect("reads Hindi habitual present");
    assert_eq!(
        hi_hab.realize(&hi, &en, &[]).expect("hi->en hab pres"),
        "Child reads book."
    );
    let hi_hab_past =
        SentenceAnalysis::read("बच्चा घर देखता था।", &hi).expect("reads Hindi habitual past");
    assert_eq!(
        hi_hab_past.realize(&hi, &en, &[]).expect("hi->en hab past"),
        "Child saw house."
    );
    assert_eq!(
        translate_seed("The child reads the book.", "en", "hi"),
        "बच्चा किताब पढ़ता है।"
    );
    assert_eq!(
        translate_seed("The cat reads the book.", "en", "hi"),
        "बिल्ली किताब पढ़ती है।"
    );
    assert_eq!(
        translate_seed("The child saw the house.", "en", "hi"),
        "बच्चा घर देखता था।"
    );

    // 4. Turkish differential object marking: unmarked indefinite `kitap` vs.
    // definite accusative `kitabı`.
    let tr_indef = SentenceAnalysis::read("Çocuk kitap okuyor.", &tr)
        .expect("reads Turkish bare indefinite object");
    assert_eq!(
        tr_indef.realize(&tr, &en, &[]).expect("tr indef->en"),
        "Child reads a book."
    );
    assert_eq!(
        tr_indef.realize(&tr, &tr, &[]).expect("tr indef roundtrip"),
        "Çocuk kitap okuyor."
    );
    let tr_def = SentenceAnalysis::read("Çocuk kitabı okuyor.", &tr)
        .expect("reads Turkish definite accusative object");
    assert_eq!(
        tr_def.realize(&tr, &en, &[]).expect("tr def->en"),
        "Child reads the book."
    );
    assert_eq!(
        tr_def.realize(&tr, &tr, &[]).expect("tr def roundtrip"),
        "Çocuk kitabı okuyor."
    );
    assert_eq!(
        translate_seed("The child reads the book.", "en", "tr"),
        "Çocuk kitabı okuyor."
    );

    // 5. Japanese -> Korean particle transfer chooses Hangul batchim allomorphs
    // (`아이 가` after vowel, `책 을` after consonant, `개 를` after vowel).
    let ja_vowel_subj = SentenceAnalysis::read("子供が本を読む。", &ja).expect("reads Japanese");
    assert_eq!(
        ja_vowel_subj.realize(&ja, &ko, &[]).expect("ja->ko"),
        "아이 가 책 을 읽는다."
    );
    let ja_vowel_obj = SentenceAnalysis::read("本が犬を見る。", &ja).expect("reads Japanese");
    assert_eq!(
        ja_vowel_obj.realize(&ja, &ko, &[]).expect("ja->ko obj"),
        "책 이 개 를 본다."
    );

    // 6. Portuguese contractions (`no`, `do`, `ao`) expand to seeded prepositions.
    let pt_no = SentenceAnalysis::read("O cão vê o homem no livro.", &pt)
        .expect("reads Portuguese contraction `no`");
    assert_eq!(
        pt_no.realize(&pt, &en, &[]).expect("pt no->en"),
        "The dog sees the man in the book."
    );
    let pt_do = SentenceAnalysis::read("O cão vê o livro do homem.", &pt)
        .expect("reads Portuguese contraction `do`");
    assert_eq!(
        pt_do.realize(&pt, &en, &[]).expect("pt do->en"),
        "The dog sees the book of the man."
    );
    let pt_ao = SentenceAnalysis::read("O cão vê o livro ao homem.", &pt)
        .expect("reads Portuguese contraction `ao`");
    assert_eq!(
        pt_ao.realize(&pt, &en, &[]).expect("pt ao->en"),
        "The dog sees the book to the man."
    );

    // 7 & 8. Dutch copular negation (`niet` before predicate adj) and
    // attributive `grote` vs. predicative `groot`.
    assert_eq!(
        translate_seed("The house is not big.", "en", "nl"),
        "Het huis is niet groot."
    );
    assert_eq!(
        translate_seed("The dog is big.", "en", "nl"),
        "De hond is groot."
    );
    assert_eq!(
        translate_seed("The big dog sees the house.", "en", "nl"),
        "De grote hond ziet het huis."
    );
    assert_eq!(
        translate_seed("The big house is big.", "en", "nl"),
        "Het grote huis is groot."
    );
    let nl_attr = SentenceAnalysis::read("De grote hond ziet het huis.", &nl)
        .expect("reads Dutch attributive `grote`");
    assert_eq!(
        nl_attr.realize(&nl, &en, &[]).expect("nl attr->en"),
        "The big dog sees the house."
    );
    assert_eq!(
        nl_attr.realize(&nl, &ru, &[]).expect("nl attr->ru"),
        "Большая собака видит дом."
    );

    // 9. Polish genitive of negation (`Pies nie widzi domu.` vs. affirmative `Pies widzi dom.`).
    assert_eq!(
        translate_seed("The dog sees the house.", "en", "pl"),
        "Pies widzi dom."
    );
    assert_eq!(
        translate_seed("The dog does not see the house.", "en", "pl"),
        "Pies nie widzi domu."
    );
    let pl_neg = SentenceAnalysis::read("Pies nie widzi domu.", &pl)
        .expect("reads Polish genitive of negation");
    assert_eq!(
        pl_neg.realize(&pl, &en, &[]).expect("pl neg->en"),
        "Dog does not see house."
    );
    assert_eq!(
        pl_neg.realize(&pl, &ru, &[]).expect("pl neg->ru"),
        "Собака не видит дом."
    );

    // 10. Japanese copular negation (`じゃなかった`) preserves negation in Korean (`안`).
    let mut ja_quiet_pack =
        uast_natural_language::LanguagePack::new(uast_natural_language::PackMetadata {
            name: "Japanese Quiet".to_string(),
            language: ja.clone(),
            version: "0.1.0".to_string(),
            license: "MIT".to_string(),
            source: None,
        });
    ja_quiet_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "静か".to_string(),
        language: ja.clone(),
        upos: Some(uast_core::UPos::Adj),
        concepts: vec!["uast:quiet".parse().unwrap()],
        ..uast_core::Lexeme::default()
    });
    let mut ja_ko_store = uast_natural_language::PackStore::with_builtins();
    ja_ko_store.add(ja_quiet_pack);
    assert_eq!(
        ja_ko_store
            .translate_sentence("家が静かじゃなかった。", &ja, &ko, &[])
            .expect("ja neg cop->ko"),
        "집 이 안 조용했다."
    );

    // 11. Portuguese feminine `a + a -> à` contraction parses and realizes cleanly.
    let pt_a_fem = SentenceAnalysis::read("O cão vê o livro à criança.", &pt)
        .expect("reads Portuguese feminine contraction `à`");
    assert_eq!(
        pt_a_fem.realize(&pt, &en, &[]).expect("pt à->en"),
        "The dog sees the book to the child."
    );
    assert_eq!(
        translate_seed("The dog sees the book to the child.", "en", "pt"),
        "O cão vê o livro à criança."
    );

    // 12. Russian agreeing short adjectives (`Variant=Short` + `Gender`/`Number`)
    // preserve feminine/masculine agreement in language packs.
    let mut ru_short_pack =
        uast_natural_language::LanguagePack::new(uast_natural_language::PackMetadata {
            name: "Russian Short Adj".to_string(),
            language: ru.clone(),
            version: "0.1.0".to_string(),
            license: "MIT".to_string(),
            source: None,
        });
    ru_short_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "великий".to_string(),
        language: ru.clone(),
        upos: Some(uast_core::UPos::Adj),
        inflections: vec![
            uast_core::Inflection {
                form: "велик".to_string(),
                features: vec![
                    "Gender=Masc".parse().unwrap(),
                    "Number=Sing".parse().unwrap(),
                    "Variant=Short".parse().unwrap(),
                ],
                dialect: None,
            },
            uast_core::Inflection {
                form: "велика".to_string(),
                features: vec![
                    "Gender=Fem".parse().unwrap(),
                    "Number=Sing".parse().unwrap(),
                    "Variant=Short".parse().unwrap(),
                ],
                dialect: None,
            },
        ],
        ..uast_core::Lexeme::default()
    });
    let mut store = uast_natural_language::PackStore::with_builtins();
    store.add(ru_short_pack);
    assert_eq!(
        store
            .translate_sentence("Книга велика.", &ru, &ru, &[])
            .expect("round-trips Russian feminine short adjective"),
        "Книга велика."
    );
    assert_eq!(
        store
            .translate_sentence("Дом велик.", &ru, &ru, &[])
            .expect("round-trips Russian masculine short adjective"),
        "Дом велик."
    );
}
