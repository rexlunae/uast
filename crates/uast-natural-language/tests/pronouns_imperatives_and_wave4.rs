use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn milestone14_edge_cases_v2_copula_brackets_infinitives_and_bare_futures() {
    let en = tag("en");
    let de = tag("de");
    let nl = tag("nl");
    let ru = tag("ru");
    let vi = tag("vi");
    let id = tag("id");
    let es = tag("es");

    // 1. German & Dutch V2 modal/future copula bracket round-trips (`wird groß sein`, `zal groot zijn`).
    let de_fut_cop = SentenceAnalysis::read("Das Haus wird groß sein.", &de)
        .expect("reads German V2 future copula bracket");
    assert_eq!(
        de_fut_cop.realize(&de, &en, &[]).expect("de->en fut cop"),
        "The house will be big."
    );
    assert_eq!(
        de_fut_cop.realize(&de, &nl, &[]).expect("de->nl fut cop"),
        "Het huis zal groot zijn."
    );
    let nl_fut_cop = SentenceAnalysis::read("Het huis zal groot zijn.", &nl)
        .expect("reads Dutch V2 future copula bracket");
    assert_eq!(
        nl_fut_cop.realize(&nl, &en, &[]).expect("nl->en fut cop"),
        "The house will be big."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Haus wird nicht groß sein.", &de)
            .expect("reads German negated V2 future copula bracket")
            .realize(&de, &en, &[])
            .expect("de->en neg fut cop"),
        "The house will not be big."
    );

    // 2. Reject ungrammatical finite copula under future/modal auxiliary.
    assert!(
        SentenceAnalysis::read("Will the house is big?", &en).is_err(),
        "inverted future auxiliary must require infinitive `be`, not finite `is`"
    );
    assert!(
        SentenceAnalysis::read("The house will is big.", &en).is_err(),
        "declarative future auxiliary must require infinitive `be`, not finite `is`"
    );

    // 3. Indonesian bare future adjective (`Rumah akan besar.`), never `Rumah akan adalah besar.`.
    assert_eq!(
        SentenceAnalysis::read("Nhà sẽ lớn.", &vi)
            .unwrap()
            .realize(&vi, &id, &[])
            .expect("vi->id bare fut adj"),
        "Rumah akan besar."
    );
    assert_eq!(
        SentenceAnalysis::read("The house will be big.", &en)
            .unwrap()
            .realize(&en, &id, &[])
            .expect("en->id bare fut adj"),
        "Rumah akan besar."
    );
    assert_eq!(
        SentenceAnalysis::read("Rumah akan besar.", &id)
            .expect("reads Indonesian bare future adjective")
            .realize(&id, &en, &[])
            .expect("id->en bare fut adj"),
        "House will be big."
    );

    // 4. Subjectless Vietnamese future (`Sẽ lớn.`) refuses lowering into targets that cannot
    //    realize a tense-bearing copula without a subject (never silently emits bare `Grande.`).
    let vi_bare_fut = SentenceAnalysis::read("Sẽ lớn.", &vi).expect("reads subjectless vi future");
    assert!(
        vi_bare_fut.realize(&vi, &es, &[]).is_err(),
        "must not drop future tense on subjectless Vietnamese predicate into bare Spanish adjective"
    );
    assert!(
        vi_bare_fut.realize(&vi, &en, &[]).is_err(),
        "must not drop future tense on subjectless Vietnamese predicate into bare English adjective"
    );

    // 5. Russian modal copular question retains infinitive `быть` instead of dropping it as bare present.
    let ru_modal_q = SentenceAnalysis::read("Can the house be big?", &en)
        .unwrap()
        .realize(&en, &ru, &[])
        .expect("en->ru modal copular question");
    assert!(
        ru_modal_q.contains("быть"),
        "Russian modal question must keep infinitive `быть`, got: {ru_modal_q:?}"
    );
}

#[test]
fn personal_pronouns_transfer_person_number_and_gender_across_families() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");

    // 1. Gendered past & bare-predicate agreement in Russian from English `she`/`he`/`they`.
    assert_eq!(
        SentenceAnalysis::read("She read the book.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru she past"),
        "Она читала книгу."
    );
    assert_eq!(
        SentenceAnalysis::read("He is big.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru he cop"),
        "Он большой."
    );
    assert_eq!(
        SentenceAnalysis::read("She is big.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru she cop"),
        "Она большая."
    );
    assert_eq!(
        SentenceAnalysis::read("They were big.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru they past cop"),
        "Они были большие."
    );

    // 2. First-person plural future lowered from one English analysis into 4 languages.
    let we_fut =
        SentenceAnalysis::read("We will see the house.", &en).expect("reads 1pl future clause");
    assert_eq!(
        we_fut.realize(&en, &ru, &[]).expect("en->ru we fut"),
        "Мы будем видеть дом."
    );
    assert_eq!(
        we_fut.realize(&en, &de, &[]).expect("en->de we fut"),
        "Wir werden das Haus sehen."
    );
    assert_eq!(
        we_fut.realize(&en, &fr, &[]).expect("en->fr we fut"),
        "Nous verrons la maison."
    );
    assert_eq!(
        we_fut.realize(&en, &es, &[]).expect("en->es we fut"),
        "Nosotros veremos la casa."
    );

    // 3. Second-person singular present lowered from one English analysis into 4 languages.
    let you_see =
        SentenceAnalysis::read("You see the house.", &en).expect("reads 2sg present clause");
    assert_eq!(
        you_see.realize(&en, &ru, &[]).expect("en->ru you"),
        "Ты видишь дом."
    );
    assert_eq!(
        you_see.realize(&en, &de, &[]).expect("en->de you"),
        "Du siehst das Haus."
    );
    assert_eq!(
        you_see.realize(&en, &fr, &[]).expect("en->fr you"),
        "Tu vois la maison."
    );
    assert_eq!(
        you_see.realize(&en, &es, &[]).expect("en->es you"),
        "Tú ves la casa."
    );

    // 4. Reverse Russian -> English pronoun & tense recovery.
    assert_eq!(
        SentenceAnalysis::read("Она читала книгу.", &ru)
            .unwrap()
            .realize(&ru, &en, &[])
            .expect("ru->en she read"),
        "She read book."
    );
    assert_eq!(
        SentenceAnalysis::read("Мы будем видеть дом.", &ru)
            .unwrap()
            .realize(&ru, &en, &[])
            .expect("ru->en we will see"),
        "We will see house."
    );
}

#[test]
fn imperatives_cross_translate_bidirectionally_across_families() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let pl = tag("pl");
    let uk = tag("uk");
    let tr = tag("tr");
    let ca = tag("ca");
    let hr = tag("hr");
    let sk = tag("sk");
    let bg = tag("bg");
    let lt = tag("lt");
    let et = tag("et");

    // One English imperative analysis lowers into 13 target languages across 5 families.
    let imp = SentenceAnalysis::read("Read the book!", &en).expect("reads English imperative");
    assert_eq!(
        imp.realize(&en, &ru, &[]).expect("en->ru imp"),
        "Читай книгу!"
    );
    assert_eq!(
        imp.realize(&en, &de, &[]).expect("en->de imp"),
        "Lies das Buch!"
    );
    assert_eq!(
        imp.realize(&en, &fr, &[]).expect("en->fr imp"),
        "Lis le livre!"
    );
    assert_eq!(
        imp.realize(&en, &es, &[]).expect("en->es imp"),
        "Lee el libro!"
    );
    assert_eq!(
        imp.realize(&en, &pl, &[]).expect("en->pl imp"),
        "Czytaj książkę!"
    );
    assert_eq!(
        imp.realize(&en, &uk, &[]).expect("en->uk imp"),
        "Читай книгу!"
    );
    assert_eq!(
        imp.realize(&en, &tr, &[]).expect("en->tr imp"),
        "Kitabı oku!"
    );
    assert_eq!(
        imp.realize(&en, &ca, &[]).expect("en->ca imp"),
        "Llegeix el llibre!"
    );
    assert_eq!(
        imp.realize(&en, &hr, &[]).expect("en->hr imp"),
        "Čitaj knjigu!"
    );
    assert_eq!(
        imp.realize(&en, &sk, &[]).expect("en->sk imp"),
        "Čítaj knihu!"
    );
    assert_eq!(
        imp.realize(&en, &bg, &[]).expect("en->bg imp"),
        "Чети книгата!"
    );
    assert_eq!(
        imp.realize(&en, &lt, &[]).expect("en->lt imp"),
        "Skaityk knygą!"
    );
    assert_eq!(
        imp.realize(&en, &et, &[]).expect("en->et imp"),
        "Loe raamatut!"
    );

    // Reverse imperative parsing -> English across Slavic, Germanic, Romance, and Turkic.
    assert_eq!(
        SentenceAnalysis::read("Читай книгу!", &ru)
            .expect("reads Russian imperative")
            .realize(&ru, &en, &[])
            .expect("ru->en imp"),
        "Read book!"
    );
    assert_eq!(
        SentenceAnalysis::read("Lies das Buch!", &de)
            .expect("reads German imperative")
            .realize(&de, &en, &[])
            .expect("de->en imp"),
        "Read the book!"
    );
    assert_eq!(
        SentenceAnalysis::read("Lis le livre!", &fr)
            .expect("reads French imperative")
            .realize(&fr, &en, &[])
            .expect("fr->en imp"),
        "Read the book!"
    );
    assert_eq!(
        SentenceAnalysis::read("Lee el libro!", &es)
            .expect("reads Spanish imperative")
            .realize(&es, &en, &[])
            .expect("es->en imp"),
        "Read the book!"
    );
    assert_eq!(
        SentenceAnalysis::read("Kitabı oku!", &tr)
            .expect("reads Turkish SOV imperative")
            .realize(&tr, &en, &[])
            .expect("tr->en imp"),
        "Read the book!"
    );
}

#[test]
fn wave4_world_languages_bring_builtin_profiles_to_40() {
    assert_eq!(LanguageProfile::languages().len(), 40);

    let en = tag("en");
    let ru = tag("ru");
    let bg = tag("bg");
    let hr = tag("hr");
    let sk = tag("sk");
    let ca = tag("ca");
    let lt = tag("lt");
    let et = tag("et");
    let fi = tag("fi");
    let ms = tag("ms");
    let tl = tag("tl");
    let ur = tag("ur");

    // 1. Bulgarian (Cyrillic, suffixed definites, `ще` future).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &bg, &[])
            .expect("en->bg cop"),
        "Къщата е голяма."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &bg, &[])
            .expect("en->bg neg"),
        "Къщата не е голяма."
    );
    let bg_fut = SentenceAnalysis::read("Кучето ще вижда къщата.", &bg)
        .expect("reads Bulgarian future clause");
    assert_eq!(
        bg_fut.realize(&bg, &en, &[]).expect("bg->en fut"),
        "The dog will see the house."
    );

    // 2. Croatian (fused `nije` negation + `će` future).
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &hr, &[])
            .expect("en->hr nije"),
        "Kuća nije velika."
    );
    assert_eq!(
        SentenceAnalysis::read("Kuća nije velika.", &hr)
            .expect("reads Croatian fused nije")
            .realize(&hr, &en, &[])
            .expect("hr->en nije"),
        "House is not big."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &hr, &[])
            .expect("en->hr fut"),
        "Pas će vidjeti kuću."
    );

    // 3. Slovak (West Slavic `bude` future + `nie` negation).
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &sk, &[])
            .expect("en->sk neg"),
        "Dom nie je veľký."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &sk, &[])
            .expect("en->sk fut"),
        "Pes bude vidieť dom."
    );

    // 4. Catalan (Romance articles + synthetic future).
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &ca, &[])
            .expect("en->ca fut"),
        "El gos veurà la casa."
    );
    assert_eq!(
        SentenceAnalysis::read("A dog sees a house.", &en)
            .unwrap()
            .realize(&en, &ca, &[])
            .expect("en->ca indef"),
        "Un gos veu una casa."
    );

    // 5. Lithuanian (Baltic case + synthetic future).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &lt, &[])
            .expect("en->lt cop"),
        "Namas yra didelis."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &lt, &[])
            .expect("en->lt fut"),
        "Šuo matys namą."
    );

    // 6. Estonian & Finnish (Finnic connegative `ei ole` / `ei näe`).
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &et, &[])
            .expect("en->et neg cop"),
        "Maja ei ole suur."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog does not see the house.", &en)
            .unwrap()
            .realize(&en, &et, &[])
            .expect("en->et neg verb"),
        "Koer ei näe maja."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &fi, &[])
            .expect("en->fi neg cop"),
        "Talo ei ole suuri."
    );

    // 7. Malay (Austronesian bare predicates, `boleh`, `akan`).
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &ms, &[])
            .expect("en->ms bare neg"),
        "Rumah tidak besar."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog can not see the house.", &en)
            .unwrap()
            .realize(&en, &ms, &[])
            .expect("en->ms boleh"),
        "Anjing tidak boleh melihat rumah."
    );

    // 8. Tagalog (Austronesian VSO, bare predicate-initial adj, `ang`/`ng` case markers).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &tl, &[])
            .expect("en->tl vso adj"),
        "Malaki ang bahay."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &tl, &[])
            .expect("en->tl vso neg"),
        "Hindi malaki ang bahay."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &tl, &[])
            .expect("en->tl vso fut"),
        "Makakakita ang aso ng bahay."
    );
    let tl_vso = SentenceAnalysis::read("Nakakakita ang aso ng bahay.", &tl)
        .expect("reads Tagalog VSO clause");
    assert_eq!(
        tl_vso.realize(&tl, &en, &[]).expect("tl->en"),
        "The dog sees the house."
    );
    assert_eq!(
        tl_vso.realize(&tl, &ru, &[]).expect("tl->ru"),
        "Собака видит дом."
    );

    // 9. Urdu (Indo-Aryan SOV in Perso-Arabic script with `۔`, habitual `ہے`, past `تھی`).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &ur, &[])
            .expect("en->ur cop"),
        "گھر بڑا ہے۔"
    );
    assert_eq!(
        SentenceAnalysis::read("The book was big.", &en)
            .unwrap()
            .realize(&en, &ur, &[])
            .expect("en->ur fem past"),
        "کتاب بڑی تھی۔"
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &ur, &[])
            .expect("en->ur sov verb"),
        "کتا گھر دیکھتا ہے۔"
    );
    let ur_read =
        SentenceAnalysis::read("بچہ کتاب پڑھتا ہے۔", &ur).expect("reads Urdu SOV habitual clause");
    assert_eq!(
        ur_read.realize(&ur, &en, &[]).expect("ur->en"),
        "Child reads book."
    );
}
