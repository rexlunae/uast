//! Milestone 16 integration tests:
//! - Part A: French pre-verbal clitic round-tripping, `j'`/`m'`/`t'` elision,
//!   affirmative imperative enclitics (`Vois-le!`, `Vois-moi!`), Lithuanian/Finnish
//!   polarity-sensitive direct-object case (`Case=Gen`/`Case=Par`), German formal
//!   `Sie` vs 3pl `sie`, and same-concept dialect overlay merge safety.
//! - Part B: Synthetic <-> analytic comparatives (`Degree=Cmp`, `uast:more`,
//!   `uast:than` <-> Russian genitive of comparison), demonstratives (`this`/`that`),
//!   and all-person possessives (`his`/`her`/`our`/`their`) with honest ambiguity
//!   preservation for syncretic French `son`/`sa`, German `ihr`, and Spanish `su`.
//! - Part C: 10 Wave-6 built-in world languages (`be`, `mk`, `sr`, `sq`, `ga`,
//!   `eu`, `az`, `te`, `mr`, `am` — 60 built-in languages total).

use uast_core::LanguageTag;
use uast_natural_language::{LanguagePack, LanguageProfile, PackMetadata, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn french_clitics_elisions_imperative_enclitics_polarity_cases_and_pack_merge() {
    let en = tag("en");
    let fr = tag("fr");
    let fi = tag("fi");
    let lt = tag("lt");

    // 1. Unambiguous French pre-verbal object clitics (`me`, `nous`, `les`) round-trip
    //    cleanly across affirmative, negated, and modal clauses, while 3sg `le`/`la`
    //    (which cover both animate `him`/`her` and inanimate `it`) realize cleanly from
    //    English `him`/`her` and honestly refuse to guess animacy in reverse.
    for (french, english) in [
        ("L'enfant me voit.", "The child sees me."),
        ("L'enfant ne me voit pas.", "The child does not see me."),
        ("L'enfant peut me voir.", "The child can see me."),
        ("L'enfant nous voit.", "The child sees us."),
        ("L'enfant ne nous voit pas.", "The child does not see us."),
        ("L'enfant peut nous voir.", "The child can see us."),
        (
            "L'enfant ne peut pas nous voir.",
            "The child can not see us.",
        ),
        ("L'enfant les voit.", "The child sees them."),
    ] {
        assert_eq!(
            SentenceAnalysis::read(french, &fr)
                .unwrap_or_else(|e| panic!("failed to read {french:?}: {e}"))
                .realize(&fr, &en, &[])
                .unwrap_or_else(|e| panic!("failed to realize {french:?} -> en: {e}")),
            english
        );
        assert_eq!(
            SentenceAnalysis::read(english, &en)
                .unwrap_or_else(|e| panic!("failed to read {english:?}: {e}"))
                .realize(&en, &fr, &[])
                .unwrap_or_else(|e| panic!("failed to realize {english:?} -> fr: {e}")),
            french
        );
    }
    for (english, french) in [
        ("The child sees him.", "L'enfant le voit."),
        ("The child sees her.", "L'enfant la voit."),
        ("The child does not see him.", "L'enfant ne le voit pas."),
        ("The child can see him.", "L'enfant peut le voir."),
        (
            "The child can not see him.",
            "L'enfant ne peut pas le voir.",
        ),
    ] {
        assert_eq!(
            SentenceAnalysis::read(english, &en)
                .unwrap()
                .realize(&en, &fr, &[])
                .unwrap_or_else(|e| panic!("en->fr {english:?}: {e}")),
            french
        );
        assert!(
            SentenceAnalysis::read(french, &fr)
                .expect("reads French 3sg clitic")
                .realize(&fr, &en, &[])
                .is_err(),
            "French 3sg clitic {french:?} must not guess him/her vs it"
        );
    }
    assert!(
        SentenceAnalysis::read("The child sees it.", &en)
            .expect("reads English accusative it")
            .realize(&en, &fr, &[])
            .is_err(),
        "English `it` must not guess masculine `le` vs feminine `la` in French"
    );

    // 2. French `j'` elision reverse expansion (`J'étais un homme.`).
    assert_eq!(
        SentenceAnalysis::read("J'étais un homme.", &fr)
            .expect("reads elided j'étais")
            .realize(&fr, &en, &[])
            .expect("fr->en j'étais"),
        "I was a man."
    );

    // 3. French affirmative imperative object pronouns use hyphenated enclitics
    //    (`Vois-les!`, `Vois-moi!`, `Vois-nous!` bidirectionally; `Vois-le!`/`Vois-la!`
    //    forward from English and refusing to invent animacy in reverse).
    for (english, french) in [
        ("See them!", "Vois-les!"),
        ("See me!", "Vois-moi!"),
        ("See us!", "Vois-nous!"),
    ] {
        assert_eq!(
            SentenceAnalysis::read(english, &en)
                .unwrap()
                .realize(&en, &fr, &[])
                .unwrap_or_else(|e| panic!("en->fr {english:?}: {e}")),
            french
        );
        assert_eq!(
            SentenceAnalysis::read(french, &fr)
                .unwrap_or_else(|e| panic!("read {french:?}: {e}"))
                .realize(&fr, &en, &[])
                .unwrap_or_else(|e| panic!("fr->en {french:?}: {e}")),
            english
        );
    }
    for (english, french) in [("See him!", "Vois-le!"), ("See her!", "Vois-la!")] {
        assert_eq!(
            SentenceAnalysis::read(english, &en)
                .unwrap()
                .realize(&en, &fr, &[])
                .unwrap_or_else(|e| panic!("en->fr {english:?}: {e}")),
            french
        );
        assert!(
            SentenceAnalysis::read(french, &fr)
                .expect("reads French 3sg imperative enclitic")
                .realize(&fr, &en, &[])
                .is_err(),
            "French imperative enclitic {french:?} must not guess him/her vs it"
        );
    }

    // 4. Negated direct-object case: Lithuanian requires `Case=Gen` and Finnish
    //    requires `Case=Par`, rejecting wrong-case accusative forms.
    assert!(
        SentenceAnalysis::read("Šuo nemato namą.", &lt).is_err(),
        "Lithuanian negated verb must reject accusative `namą`"
    );
    assert!(
        SentenceAnalysis::read("Koira ei näe talon.", &fi).is_err(),
        "Finnish negated verb must reject accusative `talon`"
    );

    // 5. Same-concept dialect overlay must not drop broader `Case=Acc,Nom` base
    //    inflections when the overlay only lists `Case=Nom`.
    let de_at = tag("de-AT");
    let mut overlay = LanguagePack::new(PackMetadata {
        name: "Austrian German overlay".to_string(),
        language: de_at.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    overlay.catalog.lexicon.push(uast_core::Lexeme {
        headword: "Haus".to_string(),
        language: de_at.clone(),
        upos: Some(uast_core::UPos::Noun),
        concepts: vec!["uast:house".parse().expect("uast:house")],
        inflections: vec![uast_core::Inflection {
            form: "Haus".to_string(),
            features: vec![
                "Case=Nom".parse().expect("Case=Nom"),
                "Gender=Neut".parse().expect("Gender=Neut"),
                "Number=Sing".parse().expect("Number=Sing"),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    let mut store = uast_natural_language::PackStore::with_builtins();
    store.add(overlay);
    let parsed_de_at = store
        .read_sentence("Der Hund sieht das Haus.", &de_at)
        .expect("base Acc reading of Haus survives same-concept overlay");
    assert_eq!(
        store
            .realize_analysis(&parsed_de_at, &de_at, &en, &[])
            .expect("de-AT->en with same-concept overlay"),
        "The dog sees the house."
    );
}

#[test]
fn comparatives_demonstratives_and_all_person_possessives_cross_translate_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One comparative analysis lowers across synthetic (`bigger`, `größer`,
    //    `больше`), analytic (`plus grande`, `más grande`, `pli granda`), and
    //    `than`/`als`/`que`/`ol` <-> Russian bare genitive of comparison.
    let en_cmp = SentenceAnalysis::read("The house is bigger than the book.", &en)
        .expect("reads English comparative");
    assert_eq!(
        en_cmp.realize(&en, &ru, &[]).expect("en->ru cmp"),
        "Дом больше книги."
    );
    assert_eq!(
        en_cmp.realize(&en, &de, &[]).expect("en->de cmp"),
        "Das Haus ist größer als das Buch."
    );
    assert_eq!(
        en_cmp.realize(&en, &fr, &[]).expect("en->fr cmp"),
        "La maison est plus grande que le livre."
    );
    assert_eq!(
        en_cmp.realize(&en, &es, &[]).expect("en->es cmp"),
        "La casa es más grande que el libro."
    );
    assert_eq!(
        en_cmp.realize(&en, &eo, &[]).expect("en->eo cmp"),
        "La domo estas pli granda ol la libro."
    );

    // Reverse parsing from Russian bare genitive of comparison, German `als`,
    // French analytic `plus ... que`, Spanish `más ... que`, and Esperanto `pli ... ol`.
    let ru_cmp = SentenceAnalysis::read("Дом больше книги.", &ru)
        .expect("reads Russian bare genitive comparative");
    assert_eq!(
        ru_cmp.realize(&ru, &en, &[]).expect("ru->en cmp"),
        "House is bigger than book."
    );
    assert_eq!(
        ru_cmp.realize(&ru, &de, &[]).expect("ru->de cmp"),
        "Haus ist größer als Buch."
    );
    assert_eq!(
        ru_cmp.realize(&ru, &fr, &[]).expect("ru->fr cmp"),
        "Maison est plus grande que livre."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Haus ist größer als das Buch.", &de)
            .expect("reads German comparative")
            .realize(&de, &en, &[])
            .expect("de->en cmp"),
        "The house is bigger than the book."
    );
    assert_eq!(
        SentenceAnalysis::read("La maison est plus grande que le livre.", &fr)
            .expect("reads French analytic comparative")
            .realize(&fr, &en, &[])
            .expect("fr->en cmp"),
        "The house is bigger than the book."
    );
    assert_eq!(
        SentenceAnalysis::read("La maison est plus grande que le livre.", &fr)
            .unwrap()
            .realize(&fr, &ru, &[])
            .expect("fr->ru cmp"),
        "Дом больше книги."
    );
    assert_eq!(
        SentenceAnalysis::read("La casa es más grande que el libro.", &es)
            .expect("reads Spanish analytic comparative")
            .realize(&es, &en, &[])
            .expect("es->en cmp"),
        "The house is bigger than the book."
    );
    assert_eq!(
        SentenceAnalysis::read("La domo estas pli granda ol la libro.", &eo)
            .expect("reads Esperanto analytic comparative")
            .realize(&eo, &en, &[])
            .expect("eo->en cmp"),
        "The house is bigger than the book."
    );

    // 2. Demonstratives (`this`/`these`, `that`/`those`) across EN, RU, DE, FR (`cet`), ES.
    let this_house = SentenceAnalysis::read("This house is big.", &en).expect("reads this house");
    assert_eq!(
        this_house.realize(&en, &ru, &[]).expect("en->ru this"),
        "Этот дом большой."
    );
    assert_eq!(
        this_house.realize(&en, &de, &[]).expect("en->de this"),
        "Dieses Haus ist groß."
    );
    assert_eq!(
        this_house.realize(&en, &fr, &[]).expect("en->fr this"),
        "Cette maison est grande."
    );
    assert_eq!(
        this_house.realize(&en, &es, &[]).expect("en->es this"),
        "Esta casa es grande."
    );
    // French prevocalic `cet` covers both proximal (`this`) and distal (`that`),
    // so English -> French realizes cleanly and French -> English preserves ambiguity.
    assert_eq!(
        SentenceAnalysis::read("This child is big.", &en)
            .unwrap()
            .realize(&en, &fr, &[])
            .expect("en->fr this cet enfant"),
        "Cet enfant est grand."
    );
    assert_eq!(
        SentenceAnalysis::read("That child is big.", &en)
            .unwrap()
            .realize(&en, &fr, &[])
            .expect("en->fr that cet enfant"),
        "Cet enfant est grand."
    );
    assert!(
        SentenceAnalysis::read("Cet enfant est grand.", &fr)
            .expect("reads French cet")
            .realize(&fr, &en, &[])
            .is_err(),
        "unqualified French `cet` must not guess proximal `this` vs distal `that`"
    );
    let that_book =
        SentenceAnalysis::read("The child reads that book.", &en).expect("reads that book");
    assert_eq!(
        that_book.realize(&en, &ru, &[]).expect("en->ru that"),
        "Ребёнок читает ту книгу."
    );
    assert_eq!(
        that_book.realize(&en, &de, &[]).expect("en->de that"),
        "Das Kind liest jenes Buch."
    );
    assert_eq!(
        that_book.realize(&en, &es, &[]).expect("en->es that"),
        "El niño lee ese libro."
    );

    // 3. All-person possessives (`his`, `her`, `our`, `their`) with honest
    //    ambiguity preservation for French `son`/`sa`, German `ihr`, Spanish `su`.
    let his_house = SentenceAnalysis::read("His house is big.", &en).expect("reads his house");
    assert_eq!(
        his_house.realize(&en, &ru, &[]).expect("en->ru his"),
        "Его дом большой."
    );
    assert_eq!(
        his_house.realize(&en, &de, &[]).expect("en->de his"),
        "Sein Haus ist groß."
    );
    assert_eq!(
        his_house.realize(&en, &fr, &[]).expect("en->fr his"),
        "Sa maison est grande."
    );
    assert_eq!(
        his_house.realize(&en, &es, &[]).expect("en->es his"),
        "Su casa es grande."
    );
    let our_houses = SentenceAnalysis::read("Our houses are big.", &en).expect("reads our houses");
    assert_eq!(
        our_houses.realize(&en, &ru, &[]).expect("en->ru our"),
        "Наши дома большие."
    );
    assert_eq!(
        our_houses.realize(&en, &de, &[]).expect("en->de our"),
        "Unsere Häuser sind groß."
    );
    assert_eq!(
        our_houses.realize(&en, &fr, &[]).expect("en->fr our"),
        "Nos maisons sont grandes."
    );
    assert_eq!(
        our_houses.realize(&en, &es, &[]).expect("en->es our"),
        "Nuestras casas son grandes."
    );
    assert_eq!(
        SentenceAnalysis::read("Their house is big.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru their"),
        "Их дом большой."
    );
    assert_eq!(
        SentenceAnalysis::read("Their house is big.", &en)
            .unwrap()
            .realize(&en, &fr, &[])
            .expect("en->fr their"),
        "Leur maison est grande."
    );
    // Reverse syncretic possessives must NOT invent a single owner (`his` vs `her` vs `their`).
    assert!(
        SentenceAnalysis::read("Sa maison est grande.", &fr)
            .and_then(|a| a.realize(&fr, &en, &[]))
            .is_err(),
        "French `Sa maison` is ambiguous between `his` and `her` and must not guess"
    );
    assert!(
        SentenceAnalysis::read("Ihr Haus ist groß.", &de)
            .and_then(|a| a.realize(&de, &en, &[]))
            .is_err(),
        "German `Ihr Haus` is ambiguous between `her` and `their` and must not guess"
    );
    assert!(
        SentenceAnalysis::read("Su casa es grande.", &es)
            .and_then(|a| a.realize(&es, &en, &[]))
            .is_err(),
        "Spanish `Su casa` is ambiguous between `his`, `her`, and `their` and must not guess"
    );
}

#[test]
fn wave6_world_languages_bring_builtin_profiles_to_60() {
    assert_eq!(LanguageProfile::languages().len(), 60);

    let en = tag("en");
    let be = tag("be");
    let mk = tag("mk");
    let sr = tag("sr");
    let sq = tag("sq");
    let ga = tag("ga");
    let eu = tag("eu");
    let az = tag("az");
    let te = tag("te");
    let mr = tag("mr");
    let am = tag("am");

    // 1. Belarusian (East Slavic Cyrillic, bare present copula).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &be, &[])
            .expect("en->be cop"),
        "Дом вялікі."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog saw the house.", &en)
            .unwrap()
            .realize(&en, &be, &[])
            .expect("en->be past"),
        "Сабака бачыў дом."
    );
    assert_eq!(
        SentenceAnalysis::read("Дом вялікі.", &be)
            .unwrap()
            .realize(&be, &en, &[])
            .expect("be->en cop"),
        "House is big."
    );

    // 2. Macedonian (South Slavic Cyrillic, suffixed definite, analytic future `ќе`).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &mk, &[])
            .expect("en->mk cop"),
        "Куќата е голема."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &mk, &[])
            .expect("en->mk fut"),
        "Кучето ќе гледа куќата."
    );
    assert_eq!(
        SentenceAnalysis::read("Куќата е голема.", &mk)
            .unwrap()
            .realize(&mk, &en, &[])
            .expect("mk->en cop"),
        "The house is big."
    );

    // 3. Serbian Cyrillic (South Slavic SVO, fused negative copula `није`).
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &sr, &[])
            .expect("en->sr neg cop"),
        "Кућа није велика."
    );
    assert_eq!(
        SentenceAnalysis::read("Кућа није велика.", &sr)
            .unwrap()
            .realize(&sr, &en, &[])
            .expect("sr->en neg cop"),
        "House is not big."
    );

    // 4. Albanian (suffixed definite + linking adjective `e madhe`).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &sq, &[])
            .expect("en->sq cop"),
        "Shtëpia është e madhe."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &sq, &[])
            .expect("en->sq verb"),
        "Qeni sheh shtëpinë."
    );
    assert_eq!(
        SentenceAnalysis::read("Shtëpia është e madhe.", &sq)
            .unwrap()
            .realize(&sq, &en, &[])
            .expect("sq->en cop"),
        "The house is big."
    );

    // 5. Irish (Goidelic Celtic VSO, fused negative `níl`, lenited `ní fheiceann`).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &ga, &[])
            .expect("en->ga cop"),
        "Tá an teach mór."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &ga, &[])
            .expect("en->ga neg cop"),
        "Níl an teach mór."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &ga, &[])
            .expect("en->ga vso"),
        "Feiceann an madra an teach."
    );
    assert_eq!(
        SentenceAnalysis::read("Feiceann an madra an teach.", &ga)
            .unwrap()
            .realize(&ga, &en, &[])
            .expect("ga->en vso"),
        "The dog sees the house."
    );

    // 6. Basque (Ergative-absolutive SOV isolate: Abs copular subject vs Erg transitive subject).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &eu, &[])
            .expect("en->eu cop abs"),
        "Etxea handia da."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &eu, &[])
            .expect("en->eu verb erg"),
        "Txakurrak etxea dakusa."
    );
    assert_eq!(
        SentenceAnalysis::read("Txakurrak etxea dakusa.", &eu)
            .unwrap()
            .realize(&eu, &en, &[])
            .expect("eu->en verb erg"),
        "The dog sees the house."
    );
    assert!(
        SentenceAnalysis::read("Txakurra etxea dakusa.", &eu).is_err(),
        "Basque transitive clause must reject absolutive subject `Txakurra`"
    );

    // 7. Azerbaijani (Oghuz Turkic SOV).
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &az, &[])
            .expect("en->az fut"),
        "İt evi görəcək."
    );
    assert_eq!(
        SentenceAnalysis::read("İt evi görəcək.", &az)
            .unwrap()
            .realize(&az, &en, &[])
            .expect("az->en fut"),
        "Dog will see house."
    );

    // 8. Telugu (Dravidian SOV with gender/number agreement).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &te, &[])
            .expect("en->te cop"),
        "ఇల్లు పెద్దది."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &te, &[])
            .expect("en->te verb"),
        "కుక్క ఇంటిని చూస్తుంది."
    );
    assert_eq!(
        SentenceAnalysis::read("కుక్క ఇంటిని చూస్తుంది.", &te)
            .unwrap()
            .realize(&te, &en, &[])
            .expect("te->en verb"),
        "Dog sees house."
    );

    // 9. Marathi (Indo-Aryan Devanagari SOV, 3-gender agreement).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &mr, &[])
            .expect("en->mr cop"),
        "घर मोठे आहे."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &mr, &[])
            .expect("en->mr verb"),
        "कुत्रा घर पाहतो."
    );
    assert_eq!(
        SentenceAnalysis::read("घर मोठे आहे.", &mr)
            .unwrap()
            .realize(&mr, &en, &[])
            .expect("mr->en cop"),
        "House is big."
    );

    // 10. Amharic (Ethiopic Semitic SOV ending in `።`, suffixed definite & accusative `-ን`).
    assert_eq!(
        uast_natural_language::translation::detected_language("घर बड़ा नहीं है।")
            .as_ref()
            .map(|l| l.as_str()),
        Some("hi"),
        "Hindi sentence sharing `घर` with Marathi must still be detected as Hindi"
    );
    assert_eq!(
        uast_natural_language::translation::detected_language("घर मोठे आहे.")
            .as_ref()
            .map(|l| l.as_str()),
        Some("mr"),
        "Marathi sentence sharing `घर` with Hindi must be detected as Marathi"
    );
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &am, &[])
            .expect("en->am cop"),
        "ቤቱ ትልቅ ነው።"
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &am, &[])
            .expect("en->am verb"),
        "ውሻው ቤቱን ያያል።"
    );
    assert_eq!(
        SentenceAnalysis::read("ውሻው ቤቱን ያያል።", &am)
            .unwrap()
            .realize(&am, &en, &[])
            .expect("am->en verb"),
        "The dog sees the house."
    );
}

#[test]
fn review_fixes_comparative_loss_german_v1_irish_vso_basque_obj_whitespace_and_french_nous() {
    let en = tag("en");
    let de = tag("de");
    let fr = tag("fr");
    let ga = tag("ga");
    let eu = tag("eu");

    // 1. Comparative meaning must never be silently dropped into a positive target.
    assert!(
        SentenceAnalysis::read("The house is bigger.", &en)
            .unwrap()
            .realize(&en, &ga, &[])
            .is_err(),
        "Irish lacks comparative forms and must refuse instead of emitting positive `Tá an teach mór.`"
    );

    // 2. German V1 formal commands (`Lesen Sie das Buch.`) must not be misread as questions.
    assert!(
        SentenceAnalysis::read("Lesen Sie das Buch.", &de)
            .and_then(|a| a.realize(&de, &en, &[]))
            .is_err(),
        "period-terminated German `Lesen Sie das Buch.` must not become `Do you read the book?`"
    );
    assert_eq!(
        SentenceAnalysis::read("Lesen Sie das Buch?", &de)
            .expect("reads German V1 polar question")
            .realize(&de, &en, &[])
            .expect("de->en formal polar q"),
        "Do you read the book?"
    );

    // 3. Irish VSO copular sentences round-trip with overt post-copular subjects.
    assert_eq!(
        SentenceAnalysis::read("Tá an teach mór.", &ga)
            .expect("reads Irish affirmative VSO copular")
            .realize(&ga, &en, &[])
            .expect("ga->en cop"),
        "The house is big."
    );
    assert_eq!(
        SentenceAnalysis::read("Níl an teach mór.", &ga)
            .expect("reads Irish negative VSO copular")
            .realize(&ga, &en, &[])
            .expect("ga->en neg cop"),
        "The house is not big."
    );

    // 4. Basque omitted-subject transitive clause parses its lone absolutive phrase as `Obj`.
    let eu_obj_only = SentenceAnalysis::read("Etxea dakusa.", &eu)
        .expect("reads Basque omitted-subject absolutive object clause");
    assert!(
        eu_obj_only.analysis.words.iter().any(|w| {
            w.form.eq_ignore_ascii_case("etxea")
                && w.relation.relation == uast_core::UniversalRelation::Obj
        }),
        "lone Basque absolutive `Etxea` before transitive `dakusa` must attach as Obj"
    );

    // 5. Leading whitespace must not break German sentence-initial pronoun `Sie`.
    assert_eq!(
        SentenceAnalysis::read("  Sie liest das Buch.", &de)
            .expect("reads leading-whitespace German Sie")
            .realize(&de, &en, &[])
            .expect("de->en leading whitespace Sie"),
        "She reads the book."
    );

    // 6. French clitic `nous` parses cleanly before finite verbs and modal infinitives.
    assert_eq!(
        SentenceAnalysis::read("L'enfant nous voit.", &fr)
            .expect("reads French pre-verbal clitic nous")
            .realize(&fr, &en, &[])
            .expect("fr->en nous"),
        "The child sees us."
    );
    assert_eq!(
        SentenceAnalysis::read("L'enfant peut nous voir.", &fr)
            .expect("reads French pre-infinitive clitic nous")
            .realize(&fr, &en, &[])
            .expect("fr->en modal nous"),
        "The child can see us."
    );
}
