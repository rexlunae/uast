use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

fn translate_one(from: &str, to: &str, sentence: &str) -> String {
    let from_tag = tag(from);
    let to_tag = tag(to);
    let analyzed = SentenceAnalysis::read(sentence, &from_tag)
        .unwrap_or_else(|e| panic!("read({from:?}, {sentence:?}) failed: {e}"));
    analyzed
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|e| panic!("realize({from:?} -> {to:?}, {sentence:?}) failed: {e}"))
}

#[test]
fn spanish_gustar_pronominal_and_full_np_forward_and_reverse() {
    let es = tag("es");
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let eo = tag("eo");

    // Pronominal clitic experiencers (`me`, `te`, `nos`, `les`) and stressed
    // `a él` / `a ella` + `le` preserving masculine vs feminine gender.
    assert_eq!(
        translate_one("en", "es", "I like the book."),
        "Me gusta el libro."
    );
    assert_eq!(
        translate_one("en", "es", "I like the books."),
        "Me gustan los libros."
    );
    assert_eq!(
        translate_one("en", "es", "I liked the book."),
        "Me gustaba el libro."
    );
    assert_eq!(
        translate_one("en", "es", "I do not like the book."),
        "No me gusta el libro."
    );
    assert_eq!(
        translate_one("ru", "es", "Тебе нравится книга?"),
        "Te gusta libro?"
    );
    assert_eq!(
        translate_one("de", "es", "Magst du das Buch?"),
        "Te gusta el libro?"
    );
    // English `"you"` is genuinely ambiguous between `you_sg`/`you_pl`/`you_formal`,
    // so English -> Spanish honestly refuses rather than guessing `tú`.
    assert!(
        SentenceAnalysis::read("Do you like the book?", &en)
            .expect("reads en")
            .realize(&en, &es, &[])
            .is_err()
    );
    assert_eq!(
        translate_one("en", "es", "We like the book."),
        "Nos gusta el libro."
    );
    assert_eq!(
        translate_one("en", "es", "They like the books."),
        "A ellos les gustan los libros."
    );
    assert_eq!(
        translate_one("en", "es", "He likes the book."),
        "A él le gusta el libro."
    );
    assert_eq!(
        translate_one("en", "es", "She likes the book."),
        "A ella le gusta el libro."
    );

    // Full-NP experiencers with `a` + doubling clitic `le`/`les`, and no bogus
    // personal `a` on animate nominative stimuli (`el hombre`).
    assert_eq!(
        translate_one("en", "es", "The child likes the book."),
        "Al niño le gusta el libro."
    );
    assert_eq!(
        translate_one("en", "es", "The child likes the books."),
        "Al niño le gustan los libros."
    );
    assert_eq!(
        translate_one("en", "es", "The children like the book."),
        "A los niños les gusta el libro."
    );
    assert_eq!(
        translate_one("en", "es", "The children like the books."),
        "A los niños les gustan los libros."
    );
    assert_eq!(
        translate_one("en", "es", "The child does not like the book."),
        "Al niño no le gusta el libro."
    );
    assert_eq!(
        translate_one("en", "es", "The child liked the book."),
        "Al niño le gustaba el libro."
    );
    assert_eq!(
        translate_one("en", "es", "The child likes the man."),
        "Al niño le gusta el hombre."
    );
    assert_eq!(
        translate_one("en", "es", "I like the man."),
        "Me gusta el hombre."
    );

    // One Spanish `gustar` analysis lowers cleanly to EN, RU, DE, FR, and EO
    // without reparsing the source.
    let analyzed = SentenceAnalysis::read("Al niño le gustan los libros.", &es)
        .expect("Spanish full-NP gustar should analyse");
    assert_eq!(
        analyzed.realize(&es, &en, &[]).expect("es->en"),
        "The child likes the books."
    );
    assert_eq!(
        analyzed.realize(&es, &ru, &[]).expect("es->ru"),
        "Ребёнку нравятся книги."
    );
    assert_eq!(
        analyzed.realize(&es, &de, &[]).expect("es->de"),
        "Das Kind mag die Bücher."
    );
    assert_eq!(
        analyzed.realize(&es, &fr, &[]).expect("es->fr"),
        "L'enfant aime les livres."
    );
    assert_eq!(
        analyzed.realize(&es, &eo, &[]).expect("es->eo"),
        "La infano ŝatas la librojn."
    );

    // Pronominal and gendered reverse checks.
    assert_eq!(
        translate_one("es", "en", "Me gusta el libro."),
        "I like the book."
    );
    assert_eq!(
        translate_one("es", "ru", "Me gusta el libro."),
        "Мне нравится книга."
    );
    assert_eq!(
        translate_one("es", "en", "No me gusta el libro."),
        "I do not like the book."
    );
    assert_eq!(
        translate_one("es", "en", "¿Te gusta el libro?"),
        "Do you like the book?"
    );
    assert_eq!(
        translate_one("es", "en", "A ellos les gustan los libros."),
        "They like the books."
    );
    // Fronted nominative stimulus with pronominal dative experiencer (`El libro
    // me gusta.`, `Los libros me gustan.`, `El libro no me gusta.`).
    assert_eq!(
        translate_one("es", "en", "El libro me gusta."),
        "I like the book."
    );
    assert_eq!(
        translate_one("es", "en", "Los libros me gustan."),
        "I like the books."
    );
    assert_eq!(
        translate_one("es", "en", "El libro no me gusta."),
        "I do not like the book."
    );
    // Trailing modifiers after doubled `gustar`.
    assert_eq!(
        translate_one("es", "en", "Al niño le gusta el libro en la casa."),
        "The child likes the book in the house."
    );
    // Coordinated 3rd-person NP experiencer (`Al niño y al perro les gusta el libro.`).
    assert_eq!(
        translate_one("en", "es", "The child and the dog like the book."),
        "Al niño y al perro les gusta el libro."
    );
    assert_eq!(
        translate_one("es", "en", "A él le gusta el libro."),
        "He likes the book."
    );
    assert_eq!(
        translate_one("es", "en", "A ella le gusta el libro."),
        "She likes the book."
    );
    assert_eq!(
        translate_one("es", "ru", "A ella le gusta el libro."),
        "Ей нравится книга."
    );
    assert_eq!(
        translate_one("es", "en", "Al niño no le gusta el libro."),
        "The child does not like the book."
    );
    assert_eq!(
        translate_one("es", "en", "A los niños les gusta el libro."),
        "The children like the book."
    );

    // Russian dative-experiencer `нравиться` -> Spanish dative-experiencer `gustar`
    // (Russian has no articles, so Spanish does not invent definite articles).
    assert_eq!(
        translate_one("ru", "es", "Ребёнку нравится книга."),
        "A niño le gusta libro."
    );
    assert_eq!(
        translate_one("ru", "es", "Мне нравятся книги."),
        "Me gustan libros."
    );
}

#[test]
fn spanish_gustar_wh_questions_and_honest_rejections() {
    assert_eq!(
        translate_one("en", "es", "Who likes the book?"),
        "A quién le gusta el libro?"
    );
    assert_eq!(
        translate_one("es", "en", "¿A quién le gusta el libro?"),
        "Who likes the book?"
    );
    assert_eq!(
        translate_one("es", "ru", "¿A quién le gusta el libro?"),
        "Кому нравится книга?"
    );
    assert_eq!(
        translate_one("ru", "es", "Что тебе нравится?"),
        "Qué te gusta?"
    );
    assert_eq!(
        translate_one("es", "en", "¿Qué te gusta?"),
        "What do you like?"
    );
    assert_eq!(
        translate_one("en", "es", "What does the child like?"),
        "Qué le gusta al niño?"
    );
    assert_eq!(
        translate_one("es", "en", "¿Qué le gusta al niño?"),
        "What does the child like?"
    );

    // Honest rejections: clitic number mismatch, stimulus-verb number mismatch,
    // missing dative experiencer structure, ambiguous bare `le`/`les`,
    // controlled infinitive `gustar` complements, and mixed-person coordinated
    // experiencers (`I and the child` / `the child and I`).
    assert!(SentenceAnalysis::read("Al niño les gusta el libro.", &tag("es")).is_err());
    assert!(SentenceAnalysis::read("A los niños le gusta el libro.", &tag("es")).is_err());
    assert!(SentenceAnalysis::read("Me gustan el libro.", &tag("es")).is_err());
    assert!(SentenceAnalysis::read("El niño gusta el libro.", &tag("es")).is_err());
    assert!(SentenceAnalysis::read("Le gusta el libro.", &tag("es")).is_err());
    assert!(SentenceAnalysis::read("Les gustan los libros.", &tag("es")).is_err());
    assert!(SentenceAnalysis::read("¿Les gusta el libro?", &tag("es")).is_err());
    assert!(
        SentenceAnalysis::read("The child wants to like the book.", &tag("en"))
            .expect("reads en")
            .realize(&tag("en"), &tag("es"), &[])
            .is_err()
    );
    assert!(
        SentenceAnalysis::read("I and the child like the book.", &tag("en"))
            .expect("reads en")
            .realize(&tag("en"), &tag("es"), &[])
            .is_err()
    );
    assert!(
        SentenceAnalysis::read("The child and I like the book.", &tag("en"))
            .expect("reads en")
            .realize(&tag("en"), &tag("es"), &[])
            .is_err()
    );
}

#[test]
fn wave20_world_languages_bring_builtin_profiles_to_200() {
    let en = tag("en");
    let zh = tag("zh");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 200,
        "expected at least 200 built-in languages"
    );

    let catalog = Catalog::builtin();
    let store = PackStore::with_builtins();
    let cases: &[(&str, &str, &str, &str, &str, WritingSystem)] = &[
        (
            "nqo",
            "ߓߏ߲ ߞߊ ߓߏ߲߬ߓߊ.",
            "ߓߏ߲ ߡߊ߲ ߓߏ߲߬ߓߊ.",
            "ߥߎ߬ߟߎ ߓߏ߲ ߦߋ.",
            "ߘߋ߲ ߞߝߊ ߞߊ߬ߙߊ߲.",
            WritingSystem::Nko,
        ),
        (
            "ii",
            "ꑳꃆ。",
            "ꑳꀋꃆ。",
            "ꈌꑳꂿ。",
            "ꀻꑋꌠꁱꇑ。",
            WritingSystem::Yi,
        ),
        (
            "dz",
            "ཁྱིམ་སྦོམ་ཨིན།",
            "ཁྱིམ་སྦོམ་མེན།",
            "རོ་ཁྱི་ཁྱིམ་མཐོང་ཨིན།",
            "ཨ་ལོ་ཀི་དེབ་ལྷག་ཨིན།",
            WritingSystem::Tibetan,
        ),
        (
            "ext",
            "La casa es grandi.",
            "La casa nu es grandi.",
            "El perru vei la casa.",
            "El zagal lei el libru.",
            WritingSystem::Latin,
        ),
        (
            "pap",
            "E kas ta grandi.",
            "E kas no ta grandi.",
            "E kachó ta mira e kas.",
            "E mucha ta lesa e buki.",
            WritingSystem::Latin,
        ),
        (
            "luo",
            "Ot duong.",
            "Ot ok duong.",
            "Guok neno ot.",
            "Nyathi somo buk.",
            WritingSystem::Latin,
        ),
        (
            "din",
            "Ɣöt ee dït.",
            "Ɣöt acie dït.",
            "Jɔŋ tïŋ ɣöt.",
            "Meth kuen athör.",
            WritingSystem::Latin,
        ),
        (
            "kmb",
            "Inzo ionene.",
            "Inzo ki ionene.",
            "Imbwa imona inzo.",
            "Mona itanga divulu.",
            WritingSystem::Latin,
        ),
        (
            "umb",
            "Onjo yinene.",
            "Onjo hayi yinene.",
            "Ombwa yimola onjo.",
            "Omõla yitanga elivulu.",
            WritingSystem::Latin,
        ),
        (
            "tiv",
            "Iyou vese.",
            "Iyou vese ga.",
            "Iwa nenge iyou.",
            "Wan ôr takerada.",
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

        // One source analysis lowers to multiple targets (`en` and `zh`) without
        // inventing grammatical number on number-neutral source nouns.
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
            "script mismatch for {code}"
        );
    }

    // Papiamento past tense on both lexical verbs (`tabata mira`) and copula (`tabata grandi`).
    assert_eq!(
        translate_one("en", "pap", "The dog saw the house."),
        "E kachó tabata mira e kas."
    );
    assert_eq!(
        translate_one("pap", "en", "E kachó tabata mira e kas."),
        "The dog saw the house."
    );
    assert_eq!(
        translate_one("en", "pap", "The house was big."),
        "E kas tabata grandi."
    );
    assert_eq!(
        translate_one("pap", "en", "E kas tabata grandi."),
        "The house was big."
    );

    // Sichuan Yi modified object (`ꈌꑳꃆꂿ。`) round-trips cleanly through SOV argument parsing.
    assert_eq!(
        translate_one("en", "ii", "The dog sees the big house."),
        "ꈌꑳꃆꂿ。"
    );
    assert_eq!(
        translate_one("ii", "en", "ꈌꑳꃆꂿ。"),
        "Dog sees big house."
    );
}
