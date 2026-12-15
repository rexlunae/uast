//! Milestone 33 integration tests:
//! 1. Unified 6-language ditransitive `uast:give` (`Iobj` + `Obj`) across
//!    English (double-object and prepositional `to`), Russian (dative),
//!    German (dative), French (`donner ... à`/`au`/`aux` and `me`/`te`/`nous`
//!    clitics), Spanish (`dar ... a`/`al` and `me`/`te`/`nos` clitics), and
//!    Esperanto (`doni ... al` + nominative).
//! 2. Honest refusals for Russian `нужен` on genderless singular pronouns and
//!    Spanish non-clitic pronominal recipients of `dar` requiring clitic doubling.
//! 3. Wave-23 built-in world languages (`220 -> 230` built-in languages,
//!    including the 33rd and 34th world scripts Gothic and Lepcha):
//!    `got`, `lep`, `sd`, `ks`, `mai`, `bho`, `kok`, `new`, `kha`, `lus`.

use uast_core::{LanguageTag, UniversalRelation, WritingSystem};
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let src = tag(from);
    let dst = tag(to);
    SentenceAnalysis::read(text, &src)
        .unwrap_or_else(|e| panic!("read({from}, {text:?}) failed: {e}"))
        .realize(&src, &dst, &[])
        .unwrap_or_else(|e| panic!("realize({from}->{to}, {text:?}) failed: {e}"))
}

#[test]
fn ditransitive_give_unifies_six_languages_through_shared_iobj_semantics() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English double-object analysis lowers to all 6 targets without reparsing.
    let en_double = SentenceAnalysis::read("The man gives the child the book.", &en)
        .expect("reads English double-object give");
    assert!(
        en_double.analysis.words.iter().any(|w| {
            w.lemma.as_deref() == Some("child") && w.relation.relation == UniversalRelation::Iobj
        }),
        "double-object recipient must be Iobj: {:?}",
        en_double.analysis.words
    );
    assert_eq!(
        en_double.realize(&en, &ru, &[]).expect("en->ru give"),
        "Человек даёт ребёнку книгу."
    );
    assert_eq!(
        en_double.realize(&en, &de, &[]).expect("en->de give"),
        "Der Mann gibt dem Kind das Buch."
    );
    assert_eq!(
        en_double.realize(&en, &fr, &[]).expect("en->fr give"),
        "L'homme donne le livre à l'enfant."
    );
    assert_eq!(
        en_double.realize(&en, &es, &[]).expect("en->es give"),
        "El hombre da el libro al niño."
    );
    assert_eq!(
        en_double.realize(&en, &eo, &[]).expect("en->eo give"),
        "La viro donas la libron al la infano."
    );

    // 2. English prepositional recipient (`gives the book to the child`) normalizes
    //    to the exact same `Iobj` relation and lowers to all 6 targets, while
    //    preserving prepositional order in same-language realization.
    let en_prep = SentenceAnalysis::read("The man gives the book to the child.", &en)
        .expect("reads English prepositional give");
    assert!(
        en_prep.analysis.words.iter().any(|w| {
            w.lemma.as_deref() == Some("child") && w.relation.relation == UniversalRelation::Iobj
        }),
        "prepositional recipient must normalize to Iobj: {:?}",
        en_prep.analysis.words
    );
    assert_eq!(
        en_prep.realize(&en, &en, &[]).expect("en->en prep give"),
        "The man gives the book to the child."
    );
    assert_eq!(
        en_prep.realize(&en, &ru, &[]).expect("en prep->ru give"),
        "Человек даёт ребёнку книгу."
    );
    assert_eq!(
        en_prep.realize(&en, &de, &[]).expect("en prep->de give"),
        "Der Mann gibt dem Kind das Buch."
    );
    assert_eq!(
        en_prep.realize(&en, &fr, &[]).expect("en prep->fr give"),
        "L'homme donne le livre à l'enfant."
    );
    assert_eq!(
        en_prep.realize(&en, &es, &[]).expect("en prep->es give"),
        "El hombre da el libro al niño."
    );
    assert_eq!(
        en_prep.realize(&en, &eo, &[]).expect("en prep->eo give"),
        "La viro donas la libron al la infano."
    );

    // 3. French contractions: `à l'enfant` (blocked before vowel), `au chien`,
    //    `aux enfants`, and pronominal clitic `me` (`L'homme me donne le livre.`).
    assert_eq!(
        translate_one("en", "fr", "The man gives the dog the book."),
        "L'homme donne le livre au chien."
    );
    assert_eq!(
        translate_one("en", "fr", "The man gives the children the books."),
        "L'homme donne les livres aux enfants."
    );
    assert_eq!(
        translate_one("en", "fr", "The man gives me the book."),
        "L'homme me donne le livre."
    );
    assert_eq!(
        translate_one("de", "fr", "Der Mann gibt dir das Buch."),
        "L'homme te donne le livre."
    );
    assert_eq!(
        translate_one("en", "fr", "The man gives us the book."),
        "L'homme nous donne le livre."
    );

    // 4. One French analysis lowers to `en`, `ru`, `de`, `es`, `eo` without reparsing.
    let fr_give = SentenceAnalysis::read("L'homme donne le livre à l'enfant.", &fr)
        .expect("reads French give");
    assert_eq!(
        fr_give.realize(&fr, &en, &[]).expect("fr->en give"),
        "The man gives the child the book."
    );
    assert_eq!(
        fr_give.realize(&fr, &ru, &[]).expect("fr->ru give"),
        "Человек даёт ребёнку книгу."
    );
    assert_eq!(
        fr_give.realize(&fr, &de, &[]).expect("fr->de give"),
        "Der Mann gibt dem Kind das Buch."
    );
    assert_eq!(
        fr_give.realize(&fr, &es, &[]).expect("fr->es give"),
        "El hombre da el libro al niño."
    );
    assert_eq!(
        fr_give.realize(&fr, &eo, &[]).expect("fr->eo give"),
        "La viro donas la libron al la infano."
    );

    // 5. Spanish finite, past, clitic, and controlled-infinitive ditransitives.
    let es_give =
        SentenceAnalysis::read("El hombre da el libro al niño.", &es).expect("reads Spanish give");
    assert_eq!(
        es_give.realize(&es, &en, &[]).expect("es->en give"),
        "The man gives the child the book."
    );
    assert_eq!(
        es_give.realize(&es, &ru, &[]).expect("es->ru give"),
        "Человек даёт ребёнку книгу."
    );
    assert_eq!(
        es_give.realize(&es, &fr, &[]).expect("es->fr give"),
        "L'homme donne le livre à l'enfant."
    );
    assert_eq!(
        es_give.realize(&es, &eo, &[]).expect("es->eo give"),
        "La viro donas la libron al la infano."
    );
    assert_eq!(
        translate_one("en", "es", "The man gave the child the book."),
        "El hombre dio el libro al niño."
    );
    assert_eq!(
        translate_one("en", "es", "The man gives me the book."),
        "El hombre me da el libro."
    );
    assert_eq!(
        translate_one("en", "es", "The man wants to give the child the book."),
        "El hombre quiere dar el libro al niño."
    );

    // 6. Esperanto `doni ... al` (nominative after `al`) lowers to all other 5 targets.
    let eo_give = SentenceAnalysis::read("La viro donas la libron al la infano.", &eo)
        .expect("reads Esperanto give");
    assert_eq!(
        eo_give.realize(&eo, &en, &[]).expect("eo->en give"),
        "The man gives the child the book."
    );
    assert_eq!(
        eo_give.realize(&eo, &ru, &[]).expect("eo->ru give"),
        "Человек даёт ребёнку книгу."
    );
    assert_eq!(
        eo_give.realize(&eo, &de, &[]).expect("eo->de give"),
        "Der Mann gibt dem Kind das Buch."
    );
    assert_eq!(
        eo_give.realize(&eo, &fr, &[]).expect("eo->fr give"),
        "L'homme donne le livre à l'enfant."
    );
    assert_eq!(
        eo_give.realize(&eo, &es, &[]).expect("eo->es give"),
        "El hombre da el libro al niño."
    );

    // 7. Russian and German dative ditransitives lower into French, Spanish, Esperanto.
    let ru_give =
        SentenceAnalysis::read("Человек даёт ребёнку книгу.", &ru).expect("reads Russian give");
    assert_eq!(
        ru_give.realize(&ru, &eo, &[]).expect("ru->eo give"),
        "Viro donas libron al infano."
    );
    let de_give =
        SentenceAnalysis::read("Der Mann gibt dem Kind das Buch.", &de).expect("reads German give");
    assert_eq!(
        de_give.realize(&de, &fr, &[]).expect("de->fr give"),
        "L'homme donne le livre à l'enfant."
    );
    assert_eq!(
        de_give.realize(&de, &es, &[]).expect("de->es give"),
        "El hombre da el libro al niño."
    );
    assert_eq!(
        de_give.realize(&de, &eo, &[]).expect("de->eo give"),
        "La viro donas la libron al la infano."
    );

    // 8. Coordinated recipients insert `à`/`a`/`al` on each conjunct.
    assert_eq!(
        translate_one(
            "en",
            "fr",
            "The man gives the book to the child and the dog."
        ),
        "L'homme donne le livre à l'enfant et au chien."
    );
    assert_eq!(
        translate_one(
            "en",
            "es",
            "The man gives the book to the child and the dog."
        ),
        "El hombre da el libro al niño y al perro."
    );
    assert_eq!(
        translate_one(
            "en",
            "eo",
            "The man gives the book to the child and the dog."
        ),
        "La viro donas la libron al la infano kaj al la hundo."
    );

    // 9. Pre-verbal dative clitics (`me`/`te`/`nous`) alongside a direct object
    //    parse cleanly as `Iobj` in both French and Spanish, and Spanish
    //    recipient-first `dio al niño el libro` distinguishes recipient `a`
    //    from personal `a`.
    assert_eq!(
        translate_one("fr", "en", "L'homme me donne le livre."),
        "The man gives me the book."
    );
    assert_eq!(
        translate_one("es", "en", "El hombre me dio el libro."),
        "The man gave me the book."
    );
    assert_eq!(
        translate_one("es", "en", "El hombre dio al niño el libro."),
        "The man gave the child the book."
    );
}

#[test]
fn honest_refusals_for_spanish_undoubled_pronominal_dar_and_russian_genderless_need() {
    let en = tag("en");
    let es = tag("es");
    let ru = tag("ru");

    // Spanish `dar` with non-clitic 3rd-person pronoun recipient requires `le` doubling.
    let en_give_him = SentenceAnalysis::read("The man gives him the book.", &en)
        .expect("reads en gives him the book");
    assert!(
        en_give_him.realize(&en, &es, &[]).is_err(),
        "Spanish must refuse undoubled `*El hombre da el libro a él.`"
    );

    // Russian short-form `нужен`/`нужна`/`нужно` must not invent masculine gender
    // for a genderless singular 1st/2nd-person pronoun (`I need you.`).
    let en_need_you = SentenceAnalysis::read("I need you.", &en).expect("reads I need you.");
    assert!(
        en_need_you.realize(&en, &ru, &[]).is_err(),
        "Russian `нужен` must refuse genderless singular pronoun `you` rather than inventing masculine"
    );

    // Esperanto requires `al` for recipients of `doni`; two bare accusatives must be rejected.
    let eo = tag("eo");
    assert!(
        SentenceAnalysis::read("La viro donas la infanon la libron.", &eo).is_err(),
        "Esperanto `doni` must refuse two bare accusatives without `al`"
    );
}

#[test]
fn wave23_ten_languages_reach_230_builtins_and_34_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 230,
        "expected at least 230 built-in languages after Wave 23, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let catalog = uast_natural_language::Catalog::builtin();
    let store = PackStore::with_builtins();

    let cases: &[(&str, &str, &str, &str, &str, WritingSystem)] = &[
        (
            "got",
            "𐌸𐌰𐍄𐌰 𐍂𐌰𐌶𐌽 𐌹𐍃𐍄 𐌼𐌹𐌺𐌹𐌻.",
            "𐌸𐌰𐍄𐌰 𐍂𐌰𐌶𐌽 𐌽𐌹 𐌹𐍃𐍄 𐌼𐌹𐌺𐌹𐌻.",
            "𐍃𐌰 𐌷𐌿𐌽𐌳𐍃 𐍃𐌰𐌹𐍈𐌹𐌸 𐌸𐌰𐍄𐌰 𐍂𐌰𐌶𐌽.",
            "𐌸𐌰𐍄𐌰 𐌱𐌰𐍂𐌽 𐌿𐍃𐍃𐌹𐌲𐌲𐍅𐌹𐌸 𐌸𐍉 𐌱𐍉𐌺𐌰.",
            WritingSystem::Gothic,
        ),
        (
            "lep",
            "ᰜᰧ ᰣᰊᰧᰮ ᰃᰪᰮ.",
            "ᰜᰧ ᰣᰊᰧᰮ ᰕᰦ ᰃᰪᰮ.",
            "ᰀᰈᰪ ᰜᰧ ᰡᰧ.",
            "ᰀᰪᰱ ᰆᰨ ᰎᰨᰲ.",
            WritingSystem::Lepcha,
        ),
        (
            "sd",
            "گھر وڏو آهي۔",
            "گھر وڏو نہ آهي۔",
            "ڪتو گھر ڏسي۔",
            "ٻار ڪتاب پڙهي۔",
            WritingSystem::Arabic,
        ),
        (
            "ks",
            "گَرٕ چھُ بۆڈ۔",
            "گَرٕ چھُ نہٕ بۆڈ۔",
            "ہوٗن وُچھان گَرٕ۔",
            "شُر پَران کِتاب۔",
            WritingSystem::Arabic,
        ),
        (
            "mai",
            "घर पैघ अछि।",
            "घर पैघ नहि अछि।",
            "कुकुर घर देखैछ।",
            "नेना पोथी पढ़ैछ।",
            WritingSystem::Devanagari,
        ),
        (
            "bho",
            "घर बड़का बा।",
            "घर बड़का ना बा।",
            "कुक्कुर घर देखेला।",
            "लइका किताब पढ़ेला।",
            WritingSystem::Devanagari,
        ),
        (
            "kok",
            "घर व्हड आसा।",
            "घर व्हड ना आसा।",
            "सुणो घर पळयता।",
            "भुरगो पुस्तक वाचता।",
            WritingSystem::Devanagari,
        ),
        (
            "new",
            "छेँ तःधं दु।",
            "छेँ तःधं मदु।",
            "खिचा छेँ खनी।",
            "मचा सफू ब्वनी।",
            WritingSystem::Devanagari,
        ),
        (
            "kha",
            "Ka ïing long heh.",
            "Ka ïing ym long heh.",
            "U ksew ïohi ka ïing.",
            "U khynnah pule ka kot.",
            WritingSystem::Latin,
        ),
        (
            "lus",
            "In lian ni.",
            "In lian ni lo.",
            "Ui in hmu.",
            "Naupang lehkhabu chhiar.",
            WritingSystem::Latin,
        ),
    ];

    for &(code, cop_aff, cop_neg, verb_see, verb_read, ref expected_script) in cases {
        let lang = tag(code);
        assert_eq!(
            translate_one("en", code, "The house is big."),
            cop_aff,
            "en -> {code} copular affirmative"
        );
        assert_eq!(
            translate_one("en", code, "The house is not big."),
            cop_neg,
            "en -> {code} copular negative"
        );
        assert_eq!(
            translate_one("en", code, "The dog sees the house."),
            verb_see,
            "en -> {code} transitive see"
        );
        assert_eq!(
            translate_one("en", code, "The child reads the book."),
            verb_read,
            "en -> {code} transitive read"
        );

        // One source analysis lowers to multiple targets (`en` and `zh`).
        let analyzed_cop = SentenceAnalysis::read(cop_aff, &lang)
            .unwrap_or_else(|e| panic!("read({code}, {cop_aff:?}) failed: {e}"));
        let en_cop = analyzed_cop
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("{code} -> en copular failed: {e}"));
        assert!(
            matches!(en_cop.as_str(), "The house is big." | "House is big."),
            "{code} -> en copular was {en_cop:?}"
        );
        assert_eq!(
            analyzed_cop
                .realize(&lang, &zh, &[])
                .unwrap_or_else(|e| panic!("{code} -> zh copular failed: {e}")),
            "房子是大。",
            "{code} -> zh copular"
        );

        let analyzed_see = SentenceAnalysis::read(verb_see, &lang)
            .unwrap_or_else(|e| panic!("read({code}, {verb_see:?}) failed: {e}"));
        let en_see = analyzed_see
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("{code} -> en see failed: {e}"));
        assert!(
            matches!(
                en_see.as_str(),
                "The dog sees the house." | "Dog sees house."
            ),
            "{code} -> en see was {en_see:?}"
        );
        assert_eq!(
            analyzed_see
                .realize(&lang, &zh, &[])
                .unwrap_or_else(|e| panic!("{code} -> zh see failed: {e}")),
            "狗看房子。",
            "{code} -> zh see"
        );

        // Auto-detection identifies the language and its writing system.
        let detected = store
            .detect_language(verb_see)
            .unwrap_or_else(|| panic!("expected detection for {verb_see:?} ({code})"));
        assert_eq!(
            detected.as_str(),
            code,
            "auto-detect failed for {code} on {verb_see:?}: got {:?}",
            detected
        );
        let record = catalog
            .languages
            .iter()
            .find(|lang| lang.code.as_str() == code)
            .unwrap_or_else(|| panic!("missing catalog record for {code}"));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(expected_script),
            "unexpected script for {code}"
        );
    }

    // Extra Wave-23 grammar checks:
    // - Gothic masculine accusative (`𐌸𐌰𐌽𐌰 𐌷𐌿𐌽𐌳`) vs nominative (`𐍃𐌰 𐌷𐌿𐌽𐌳𐍃`).
    assert_eq!(
        translate_one("en", "got", "The child sees the dog."),
        "𐌸𐌰𐍄𐌰 𐌱𐌰𐍂𐌽 𐍃𐌰𐌹𐍈𐌹𐌸 𐌸𐌰𐌽𐌰 𐌷𐌿𐌽𐌳."
    );
    assert_eq!(
        translate_one("got", "en", "𐌸𐌰𐍄𐌰 𐌱𐌰𐍂𐌽 𐍃𐌰𐌹𐍈𐌹𐌸 𐌸𐌰𐌽𐌰 𐌷𐌿𐌽𐌳."),
        "The child sees the dog."
    );
    // - Lepcha pre-verbal negation on lexical verbs (`ᰕᰦ ᰡᰧ`).
    assert_eq!(
        translate_one("en", "lep", "The dog does not see the house."),
        "ᰀᰈᰪ ᰜᰧ ᰕᰦ ᰡᰧ."
    );
    assert_eq!(
        translate_one("lep", "en", "ᰀᰈᰪ ᰜᰧ ᰕᰦ ᰡᰧ."),
        "Dog does not see house."
    );
    // - Mizo post-copular negation round-trips cleanly (`In lian ni lo.`).
    assert_eq!(
        translate_one("lus", "en", "In lian ni lo."),
        "House is not big."
    );
}
