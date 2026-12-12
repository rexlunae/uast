use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn conditional_if_clauses_and_counterfactuals_cross_translate_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Indicative trailing `if`-clause lowers from one English analysis to
    //    all 5 other languages (RU, DE, FR, ES, EO).
    let en_if = SentenceAnalysis::read("The dog sees the house if the child reads the book.", &en)
        .expect("reads en trailing if-clause");
    assert_eq!(
        en_if.realize(&en, &ru, &[]).expect("en->ru if"),
        "Собака видит дом, если ребёнок читает книгу."
    );
    assert_eq!(
        en_if.realize(&en, &de, &[]).expect("en->de if"),
        "Der Hund sieht das Haus, falls das Kind das Buch liest."
    );
    assert_eq!(
        en_if.realize(&en, &fr, &[]).expect("en->fr if"),
        "Le chien voit la maison si l'enfant lit le livre."
    );
    assert_eq!(
        en_if.realize(&en, &es, &[]).expect("en->es if"),
        "El perro ve la casa si el niño lee el libro."
    );
    assert_eq!(
        en_if.realize(&en, &eo, &[]).expect("en->eo if"),
        "La hundo vidas la domon se la infano legas la libron."
    );

    // 2. Fronted `if`-clauses across EN, RU, DE (including V2 main-clause modal
    //    and conditional brackets!), FR, ES, and EO.
    assert_eq!(
        SentenceAnalysis::read(
            "If the child reads the book, the dog will see the house.",
            &en
        )
        .expect("reads en fronted if")
        .realize(&en, &ru, &[])
        .expect("en->ru fronted if"),
        "Собака будет видеть дом, если ребёнок читает книгу."
    );
    assert_eq!(
        SentenceAnalysis::read("Если ребёнок читает книгу, собака видит дом.", &ru)
            .expect("reads ru fronted если")
            .realize(&ru, &en, &[])
            .expect("ru->en fronted если"),
        "Dog sees house if child reads book."
    );
    assert_eq!(
        SentenceAnalysis::read(
            "Falls das Kind das Buch liest, sieht der Hund das Haus.",
            &de
        )
        .expect("reads de fronted falls + V2 verb")
        .realize(&de, &en, &[])
        .expect("de->en fronted falls"),
        "The dog sees the house if the child reads the book."
    );
    assert_eq!(
        SentenceAnalysis::read(
            "Falls das Kind das Buch liest, wird der Hund das Haus sehen.",
            &de
        )
        .expect("reads de fronted falls + V2 future bracket")
        .realize(&de, &en, &[])
        .expect("de->en fronted falls future"),
        "The dog will see the house if the child reads the book."
    );
    assert_eq!(
        SentenceAnalysis::read(
            "Falls das Kind das Buch liest, muss der Hund das Haus sehen.",
            &de
        )
        .expect("reads de fronted falls + V2 modal bracket")
        .realize(&de, &en, &[])
        .expect("de->en fronted falls must"),
        "The dog must see the house if the child reads the book."
    );
    assert_eq!(
        SentenceAnalysis::read("Si l'enfant lit le livre, le chien voit la maison.", &fr)
            .expect("reads fr fronted si")
            .realize(&fr, &en, &[])
            .expect("fr->en fronted si"),
        "The dog sees the house if the child reads the book."
    );
    assert_eq!(
        SentenceAnalysis::read("Si el niño lee el libro, el perro ve la casa.", &es)
            .expect("reads es fronted si")
            .realize(&es, &en, &[])
            .expect("es->en fronted si"),
        "The dog sees the house if the child reads the book."
    );
    assert_eq!(
        SentenceAnalysis::read(
            "Se la infano legas la libron, la hundo vidas la domon.",
            &eo
        )
        .expect("reads eo fronted se")
        .realize(&eo, &en, &[])
        .expect("eo->en fronted se"),
        "The dog sees the house if the child reads the book."
    );

    // 3. Counterfactual biclausal conditionals (`если бы` <-> `falls ... würde`/`wäre` <-> `se ... -us`).
    let ru_cf_trailing =
        SentenceAnalysis::read("Собака видела бы дом, если бы ребёнок читал книгу.", &ru)
            .expect("reads ru counterfactual trailing если бы");
    assert_eq!(
        ru_cf_trailing
            .realize(&ru, &ru, &[])
            .expect("ru->ru counterfactual round-trip"),
        "Собака видела бы дом, если бы ребёнок читал книгу."
    );
    assert_eq!(
        ru_cf_trailing
            .realize(&ru, &eo, &[])
            .expect("ru->eo counterfactual"),
        "Hundo vidus domon se infano legus libron."
    );
    assert_eq!(
        ru_cf_trailing
            .realize(&ru, &de, &[])
            .expect("ru->de counterfactual"),
        "Hund würde Haus sehen, falls Kind Buch lesen würde."
    );

    let ru_cf_fronted =
        SentenceAnalysis::read("Если бы ребёнок читал книгу, собака видела бы дом.", &ru)
            .expect("reads ru counterfactual fronted если бы");
    assert_eq!(
        ru_cf_fronted
            .realize(&ru, &eo, &[])
            .expect("ru->eo fronted counterfactual"),
        "Hundo vidus domon se infano legus libron."
    );
    assert_eq!(
        ru_cf_fronted
            .realize(&ru, &ru, &[])
            .expect("ru->ru fronted counterfactual round-trip"),
        "Собака видела бы дом, если бы ребёнок читал книгу."
    );

    let de_cf = SentenceAnalysis::read(
        "Falls das Haus groß wäre, würde der Hund das Haus sehen.",
        &de,
    )
    .expect("reads de fronted counterfactual copula + würde bracket");
    assert_eq!(
        de_cf
            .realize(&de, &ru, &[])
            .expect("de->ru counterfactual copula"),
        "Собака видела бы дом, если бы дом был большой."
    );
    assert_eq!(
        de_cf
            .realize(&de, &eo, &[])
            .expect("de->eo counterfactual copula"),
        "La hundo vidus la domon se la domo estus granda."
    );

    // 4. Honest refusals: ungrammatical Russian `*если бы` with present tense or
    //    duplicate `бы`, and conditional mood directly inside EN/FR/ES `if`/`si`-clauses.
    assert!(
        SentenceAnalysis::read("Собака видела бы дом, если бы ребёнок читает книгу.", &ru).is_err(),
        "Russian `если бы` must reject present-tense verb `читает`"
    );
    assert!(
        SentenceAnalysis::read("Если бы ребёнок читал бы книгу, собака видела бы дом.", &ru)
            .is_err(),
        "Russian `если бы` must reject duplicate `бы`"
    );
    assert!(
        ru_cf_trailing.realize(&ru, &fr, &[]).is_err(),
        "French must refuse conditional mood directly inside `si`-clause (`*si ... lirait`)"
    );
    assert!(
        ru_cf_trailing.realize(&ru, &es, &[]).is_err(),
        "Spanish must refuse conditional mood directly inside `si`-clause (`*si ... leería`)"
    );
    assert!(
        ru_cf_trailing.realize(&ru, &en, &[]).is_err(),
        "English must refuse conditional auxiliary directly inside `if`-clause (`*if ... would`)"
    );
}

#[test]
fn russian_dative_experiencer_modals_cross_translate_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Permission `можно` (`uast:may_modal`): bidirectional EN/DE <-> RU with
    //    dative experiencer nouns, pronouns, adjectives, numerals, and coordination.
    let ru_may =
        SentenceAnalysis::read("Собаке можно видеть дом.", &ru).expect("reads ru dative можно");
    assert_eq!(
        ru_may.realize(&ru, &en, &[]).expect("ru->en можно"),
        "Dog may see house."
    );
    assert_eq!(
        ru_may.realize(&ru, &de, &[]).expect("ru->de можно"),
        "Hund darf Haus sehen."
    );
    assert_eq!(
        ru_may
            .realize(&ru, &ru, &[])
            .expect("ru->ru можно round-trip"),
        "Собаке можно видеть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog may see the house.", &en)
            .expect("reads en may")
            .realize(&en, &ru, &[])
            .expect("en->ru may -> можно"),
        "Собаке можно видеть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The big dog may see the house.", &en)
            .expect("reads en big dog may")
            .realize(&en, &ru, &[])
            .expect("en->ru big dog may"),
        "Большой собаке можно видеть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("I may see the house.", &en)
            .expect("reads en I may")
            .realize(&en, &ru, &[])
            .expect("en->ru I may -> Мне можно"),
        "Мне можно видеть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog and the child may see the house.", &en)
            .expect("reads en coord may")
            .realize(&en, &ru, &[])
            .expect("en->ru coord may"),
        "Собаке и ребёнку можно видеть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("Two dogs may see the house.", &en)
            .expect("reads en two dogs may")
            .realize(&en, &ru, &[])
            .expect("en->ru two dogs may"),
        "Двум собакам можно видеть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund darf das Haus sehen.", &de)
            .expect("reads de darf")
            .realize(&de, &ru, &[])
            .expect("de->ru darf -> можно"),
        "Собаке можно видеть дом."
    );

    // 2. Prohibition `нельзя` (`uast:prohibit_modal`, inherently negative):
    //    expands cleanly to analytic negation across EN/DE/FR/ES/EO and round-trips in RU.
    let ru_forbid =
        SentenceAnalysis::read("Собаке нельзя видеть дом.", &ru).expect("reads ru dative нельзя");
    assert_eq!(
        ru_forbid.realize(&ru, &en, &[]).expect("ru->en нельзя"),
        "Dog must not see house."
    );
    assert_eq!(
        ru_forbid.realize(&ru, &de, &[]).expect("ru->de нельзя"),
        "Hund darf Haus nicht sehen."
    );
    assert_eq!(
        ru_forbid.realize(&ru, &fr, &[]).expect("ru->fr нельзя"),
        "Chien ne doit pas voir maison."
    );
    assert_eq!(
        ru_forbid.realize(&ru, &es, &[]).expect("ru->es нельзя"),
        "Perro no debe ver casa."
    );
    assert_eq!(
        ru_forbid.realize(&ru, &eo, &[]).expect("ru->eo нельзя"),
        "Hundo ne devas vidi domon."
    );
    assert_eq!(
        ru_forbid
            .realize(&ru, &ru, &[])
            .expect("ru->ru нельзя round-trip"),
        "Собаке нельзя видеть дом."
    );

    // 3. Necessity `нужно` & lack of obligation `не нужно` (`¬□P` <-> German `muss nicht`).
    let ru_need =
        SentenceAnalysis::read("Ребёнку нужно читать книгу.", &ru).expect("reads ru dative нужно");
    assert_eq!(
        ru_need.realize(&ru, &en, &[]).expect("ru->en нужно"),
        "Child must read book."
    );
    assert_eq!(
        ru_need.realize(&ru, &de, &[]).expect("ru->de нужно"),
        "Kind muss Buch lesen."
    );
    assert_eq!(
        ru_need.realize(&ru, &fr, &[]).expect("ru->fr нужно"),
        "Enfant doit lire livre."
    );
    assert_eq!(
        ru_need.realize(&ru, &es, &[]).expect("ru->es нужно"),
        "Niño debe leer libro."
    );
    assert_eq!(
        ru_need.realize(&ru, &eo, &[]).expect("ru->eo нужно"),
        "Infano devas legi libron."
    );
    assert_eq!(
        ru_need
            .realize(&ru, &ru, &[])
            .expect("ru->ru нужно round-trip"),
        "Ребёнку нужно читать книгу."
    );

    let ru_no_oblig = SentenceAnalysis::read("Собаке не нужно видеть дом.", &ru)
        .expect("reads ru dative не нужно");
    assert_eq!(
        ru_no_oblig.realize(&ru, &de, &[]).expect("ru->de не нужно"),
        "Hund muss Haus nicht sehen."
    );
    assert_eq!(
        ru_no_oblig
            .realize(&ru, &ru, &[])
            .expect("ru->ru не нужно round-trip"),
        "Собаке не нужно видеть дом."
    );
    assert!(
        ru_no_oblig.realize(&ru, &en, &[]).is_err(),
        "Russian lack-of-obligation `не нужно` must not become English prohibition `must not`"
    );

    // 4. Copular infinitives under dative-experiencer modals (both locative
    //    `Собаке можно быть в доме.` and adjectival `Собаке нужно/можно/нельзя быть большой.`).
    let ru_cop_inf = SentenceAnalysis::read("Собаке можно быть в доме.", &ru)
        .expect("reads ru dative можно быть в доме");
    assert_eq!(
        ru_cop_inf
            .realize(&ru, &en, &[])
            .expect("ru->en можно быть в доме"),
        "Dog may be in house."
    );
    assert_eq!(
        ru_cop_inf
            .realize(&ru, &ru, &[])
            .expect("ru->ru можно быть в доме round-trip"),
        "Собаке можно быть в доме."
    );
    assert_eq!(
        SentenceAnalysis::read("Собаке нужно быть большой.", &ru)
            .expect("reads ru dative нужно быть большой")
            .realize(&ru, &en, &[])
            .expect("ru->en нужно быть большой"),
        "Dog must be big."
    );
    assert_eq!(
        SentenceAnalysis::read("Собаке можно быть большой.", &ru)
            .expect("reads ru dative можно быть большой")
            .realize(&ru, &en, &[])
            .expect("ru->en можно быть большой"),
        "Dog may be big."
    );
    assert_eq!(
        SentenceAnalysis::read("Собаке нельзя быть большой.", &ru)
            .expect("reads ru dative нельзя быть большой")
            .realize(&ru, &en, &[])
            .expect("ru->en нельзя быть большой"),
        "Dog must not be big."
    );
    assert_eq!(
        SentenceAnalysis::read("Ребёнку нужно быть большим.", &ru)
            .expect("reads ru dative masc нужно быть большим")
            .realize(&ru, &en, &[])
            .expect("ru->en masc нужно быть большим"),
        "Child must be big."
    );
    assert!(
        SentenceAnalysis::read("Собаке нужно быть большим.", &ru).is_err(),
        "feminine dative `Собаке` must reject masculine predicate adjective `большим`"
    );

    // 5. Case, complement, and double-negation enforcement.
    assert!(
        SentenceAnalysis::read("Собака можно видеть дом.", &ru).is_err(),
        "nominative `Собака` must be rejected with dative-experiencer `можно`"
    );
    assert!(
        SentenceAnalysis::read("Собака нельзя видеть дом.", &ru).is_err(),
        "nominative `Собака` must be rejected with dative-experiencer `нельзя`"
    );
    assert!(
        SentenceAnalysis::read("Собака нужно видеть дом.", &ru).is_err(),
        "nominative `Собака` must be rejected with dative-experiencer `нужно`"
    );
    assert!(
        SentenceAnalysis::read("Собаке может видеть дом.", &ru).is_err(),
        "dative `Собаке` must be rejected with nominative-subject `может`"
    );
    assert!(
        SentenceAnalysis::read("Собаке не нельзя видеть дом.", &ru).is_err(),
        "redundant `не` before negative `нельзя` must be rejected"
    );
    assert!(
        SentenceAnalysis::read("Собаке можно видит дом.", &ru).is_err(),
        "finite `видит` must be rejected after `можно`"
    );
}

#[test]
fn wave12_world_languages_bring_builtin_profiles_to_120() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 120,
        "expected at least 120 built-in languages, got {}",
        languages.len()
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Scottish Gaelic (gd) — Celtic VSO with `tha`/`chan eil` and `chì`/`chan fhaic`.
        (
            "gd",
            "The house is big.",
            "Tha an taigh mòr.",
            "The house is big.",
        ),
        (
            "gd",
            "The house is not big.",
            "Chan eil an taigh mòr.",
            "The house is not big.",
        ),
        (
            "gd",
            "The dog sees the house.",
            "Chì an cù an taigh.",
            "The dog sees the house.",
        ),
        (
            "gd",
            "The dog does not see the house.",
            "Chan fhaic an cù an taigh.",
            "The dog does not see the house.",
        ),
        // Galician (gl) — Western Romance SVO with `o`/`a` articles and `é`/`non`.
        (
            "gl",
            "The house is big.",
            "A casa é grande.",
            "The house is big.",
        ),
        (
            "gl",
            "The house is not big.",
            "A casa non é grande.",
            "The house is not big.",
        ),
        (
            "gl",
            "The dog sees the house.",
            "O can ve a casa.",
            "The dog sees the house.",
        ),
        // Northern Sámi (se) — Uralic SVO with connegative `ii leat` & gradation.
        (
            "se",
            "The house is big.",
            "Viessu lea stuoris.",
            "House is big.",
        ),
        (
            "se",
            "The house is not big.",
            "Viessu ii leat stuoris.",
            "House is not big.",
        ),
        (
            "se",
            "The dog sees the house.",
            "Beana oaidná viesu.",
            "Dog sees house.",
        ),
        // Kabyle (kab) — Berber (Afro-Asiatic) SVO with bare stative predicates & `ur` negation.
        ("kab", "The house is big.", "Axxam meqqer.", "House is big."),
        (
            "kab",
            "The house is not big.",
            "Axxam ur meqqer.",
            "House is not big.",
        ),
        (
            "kab",
            "The dog sees the house.",
            "Aqjun yettwali axxam.",
            "Dog sees house.",
        ),
        (
            "kab",
            "The child reads the book.",
            "Aqrur yeqqar adlis.",
            "Child reads book.",
        ),
        // Kikuyu (ki) — Bantu SVO with `nĩ`/`ti` copula & noun-class agreement.
        (
            "ki",
            "The house is big.",
            "Nyũmba nĩ nene.",
            "House is big.",
        ),
        (
            "ki",
            "The house is not big.",
            "Nyũmba ti nene.",
            "House is not big.",
        ),
        (
            "ki",
            "The dog sees the house.",
            "Ngui yonaga nyũmba.",
            "Dog sees house.",
        ),
        (
            "ki",
            "The child sees the house.",
            "Mwana onaga nyũmba.",
            "Child sees house.",
        ),
        // Akan (ak) — Kwa SVO with `yɛ`/`nyɛ` copula & nasal `nhu` negation.
        ("ak", "The house is big.", "Ofie yɛ kɛse.", "House is big."),
        (
            "ak",
            "The house is not big.",
            "Ofie nyɛ kɛse.",
            "House is not big.",
        ),
        (
            "ak",
            "The dog sees the house.",
            "Ɔkraman hu ofie.",
            "Dog sees house.",
        ),
        (
            "ak",
            "The dog does not see the house.",
            "Ɔkraman nhu ofie.",
            "Dog does not see house.",
        ),
        // Ewe (ee) — Kwa SVO with postposed definite article `la` & `me-` negation.
        (
            "ee",
            "The house is big.",
            "Aƒe la lolo.",
            "The house is big.",
        ),
        (
            "ee",
            "The house is not big.",
            "Aƒe la melolo.",
            "The house is not big.",
        ),
        (
            "ee",
            "The dog sees the house.",
            "Avu la kpɔa aƒe la.",
            "The dog sees the house.",
        ),
        // Yakut / Sakha (sah) — Siberian Turkic SOV in Cyrillic.
        ("sah", "The house is big.", "Дьиэ улахан.", "House is big."),
        (
            "sah",
            "The house is not big.",
            "Дьиэ улахан буолбатах.",
            "House is not big.",
        ),
        (
            "sah",
            "The dog sees the house.",
            "Ыт дьиэни көрөр.",
            "Dog sees house.",
        ),
        (
            "sah",
            "The dog does not see the house.",
            "Ыт дьиэни көрбөт.",
            "Dog does not see house.",
        ),
        // Ossetian (os) — Iranian SOV in Cyrillic `ӕ` with `у`/`нӕу` & `нӕ`.
        ("os", "The house is big.", "Хӕдзар стыр у.", "House is big."),
        (
            "os",
            "The house is not big.",
            "Хӕдзар стыр нӕу.",
            "House is not big.",
        ),
        (
            "os",
            "The dog sees the house.",
            "Куыдз хӕдзар уыны.",
            "Dog sees house.",
        ),
        (
            "os",
            "The dog does not see the house.",
            "Куыдз хӕдзар нӕ уыны.",
            "Dog does not see house.",
        ),
        // Yiddish (yi) — Hebrew-script Germanic SVO with gender/case articles & `נישט`.
        (
            "yi",
            "The house is big.",
            "דאָס הויז איז גרויס.",
            "The house is big.",
        ),
        (
            "yi",
            "The house is not big.",
            "דאָס הויז איז נישט גרויס.",
            "The house is not big.",
        ),
        (
            "yi",
            "The dog sees the house.",
            "דער הונט זעט דאָס הויז.",
            "The dog sees the house.",
        ),
        (
            "yi",
            "The dog does not see the house.",
            "דער הונט זעט נישט דאָס הויז.",
            "The dog does not see the house.",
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

    // Lexical & script detection across all 10 Wave-12 languages (120 built-ins!).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("Tha an taigh mòr.", "gd"),
        ("A casa non é grande.", "gl"),
        ("Beana oaidná viesu.", "se"),
        ("Aqjun yettwali axxam.", "kab"),
        ("Nyũmba nĩ nene.", "ki"),
        ("Ɔkraman hu ofie.", "ak"),
        ("Avu la kpɔa aƒe la.", "ee"),
        ("Ыт дьиэни көрөр.", "sah"),
        ("Хӕдзар стыр у.", "os"),
        ("דער הונט זעט דאָס הויז.", "yi"),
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

    // Kikuyu enforces Bantu noun-class agreement on verbs.
    let ki = tag("ki");
    assert!(
        SentenceAnalysis::read("Ngui onaga nyũmba.", &ki).is_err(),
        "Kikuyu class-9 `ngui` must reject class-1 verb `onaga`"
    );
}
