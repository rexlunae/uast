//! Milestone 15 integration tests:
//! - Subject & object relative clauses (`Acl` + `PronType=Rel`) across EN, RU, DE (V2 verb-final), FR (`qui`/`que`), ES (`que`), EO (`kiu`/`kiun`)
//! - Bidirectional passive voice (`Voice=Pass`) across analytic (`en`/`de`/`fr`/`es`/`eo`) and synthetic (`ru` `-ся` + `Case=Ins` agent)
//! - Wave-5 built-in world language profiles (Georgian `ka`, Armenian `hy`, Kazakh `kk`, Uzbek `uz`, Slovenian `sl`, Latvian `lv`, Icelandic `is`, Welsh `cy`, Esperanto `eo`, Afrikaans `af` — 50 built-ins total)

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn relative_clauses_cross_translate_subject_and_object_roles_across_families() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English subject-relative analysis lowered into 5 languages across 4 families.
    let subj_rel = SentenceAnalysis::read("The dog which sees the house is big.", &en)
        .expect("reads English subject relative clause");
    assert_eq!(
        subj_rel.realize(&en, &ru, &[]).expect("en->ru subj rel"),
        "Собака, которая видит дом, большая."
    );
    assert_eq!(
        subj_rel.realize(&en, &de, &[]).expect("en->de subj rel"),
        "Der Hund, der das Haus sieht, ist groß."
    );
    assert_eq!(
        subj_rel.realize(&en, &fr, &[]).expect("en->fr subj rel"),
        "Le chien qui voit la maison est grand."
    );
    assert_eq!(
        subj_rel.realize(&en, &es, &[]).expect("en->es subj rel"),
        "El perro que ve la casa es grande."
    );
    assert_eq!(
        subj_rel.realize(&en, &eo, &[]).expect("en->eo subj rel"),
        "La hundo kiu vidas la domon estas granda."
    );

    // 2. One English object-relative analysis lowered into 5 languages (testing French
    //    `que` Acc vs `qui` Nom, German V2 verb-final, Russian feminine/animate acc).
    let obj_rel = SentenceAnalysis::read("The house which the dog sees is big.", &en)
        .expect("reads English object relative clause");
    assert_eq!(
        obj_rel.realize(&en, &ru, &[]).expect("en->ru obj rel"),
        "Дом, который собака видит, большой."
    );
    assert_eq!(
        obj_rel.realize(&en, &de, &[]).expect("en->de obj rel"),
        "Das Haus, das der Hund sieht, ist groß."
    );
    assert_eq!(
        obj_rel.realize(&en, &fr, &[]).expect("en->fr obj rel"),
        "La maison que le chien voit est grande."
    );
    assert_eq!(
        obj_rel.realize(&en, &es, &[]).expect("en->es obj rel"),
        "La casa que el perro ve es grande."
    );
    assert_eq!(
        obj_rel.realize(&en, &eo, &[]).expect("en->eo obj rel"),
        "La domo kiun la hundo vidas estas granda."
    );

    // 3. Russian feminine accusative (`которую`) and masculine animate accusative (`которого`).
    assert_eq!(
        SentenceAnalysis::read("The book which the child reads is big.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru fem acc rel"),
        "Книга, которую ребёнок читает, большая."
    );
    assert_eq!(
        SentenceAnalysis::read("The child which the dog sees is big.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru anim acc rel"),
        "Ребёнок, которого собака видит, большой."
    );

    // 4. Reverse parsing from German V2, Russian, French, and Esperanto relative clauses.
    let de_rel = SentenceAnalysis::read("Der Hund, der das Haus sieht, ist groß.", &de)
        .expect("reads German V2 subject relative clause");
    assert_eq!(
        de_rel.realize(&de, &en, &[]).expect("de->en subj rel"),
        "The dog which sees the house is big."
    );
    assert_eq!(
        de_rel.realize(&de, &ru, &[]).expect("de->ru subj rel"),
        "Собака, которая видит дом, большая."
    );
    let de_obj_rel = SentenceAnalysis::read("Das Haus, das der Hund sieht, ist groß.", &de)
        .expect("reads German V2 object relative clause");
    assert_eq!(
        de_obj_rel.realize(&de, &en, &[]).expect("de->en obj rel"),
        "The house which the dog sees is big."
    );
    let fr_obj_rel = SentenceAnalysis::read("La maison que le chien voit est grande.", &fr)
        .expect("reads French object relative clause");
    assert_eq!(
        fr_obj_rel.realize(&fr, &en, &[]).expect("fr->en obj rel"),
        "The house which the dog sees is big."
    );
    let ru_rel = SentenceAnalysis::read("Книга, которую ребёнок читает, большая.", &ru)
        .expect("reads Russian object relative clause");
    assert_eq!(
        ru_rel.realize(&ru, &en, &[]).expect("ru->en obj rel"),
        "Book which child reads is big."
    );
    // Built-in phrase table convenience API (`translation::translate_sentence`)
    // must not let `("der", "the")` clobber German relative pronoun `der`.
    assert_eq!(
        uast_natural_language::translation::translate_sentence(
            "Der Hund, der das Haus sieht, ist groß.",
            &de,
            &en,
            &[],
        )
        .as_deref(),
        Some("The dog which sees the house is big.")
    );
}

#[test]
fn passive_voice_bridges_analytic_and_synthetic_languages_bidirectionally() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English present passive analysis lowers to synthetic Russian (`видится собакой`),
    //    German `werden` passive (`wird von dem Hund gesehen`), Romance agreeing participle
    //    passives (`est vue par`, `es vista por`), and Esperanto (`estas vidata de`).
    let pres_pass = SentenceAnalysis::read("The house is seen by the dog.", &en)
        .expect("reads English present passive");
    assert_eq!(
        pres_pass.realize(&en, &ru, &[]).expect("en->ru pres pass"),
        "Дом видится собакой."
    );
    assert_eq!(
        pres_pass.realize(&en, &de, &[]).expect("en->de pres pass"),
        "Das Haus wird von dem Hund gesehen."
    );
    assert_eq!(
        pres_pass.realize(&en, &fr, &[]).expect("en->fr pres pass"),
        "La maison est vue par le chien."
    );
    assert_eq!(
        pres_pass.realize(&en, &es, &[]).expect("en->es pres pass"),
        "La casa es vista por el perro."
    );
    assert_eq!(
        pres_pass.realize(&en, &eo, &[]).expect("en->eo pres pass"),
        "La domo estas vidata de la hundo."
    );

    // 2. Past passive across English, Russian, German, French, Spanish.
    let past_pass = SentenceAnalysis::read("The house was seen by the dog.", &en)
        .expect("reads English past passive");
    assert_eq!(
        past_pass.realize(&en, &ru, &[]).expect("en->ru past pass"),
        "Дом виделся собакой."
    );
    assert_eq!(
        past_pass.realize(&en, &de, &[]).expect("en->de past pass"),
        "Das Haus wurde von dem Hund gesehen."
    );
    assert_eq!(
        past_pass.realize(&en, &fr, &[]).expect("en->fr past pass"),
        "La maison était vue par le chien."
    );
    assert_eq!(
        past_pass.realize(&en, &es, &[]).expect("en->es past pass"),
        "La casa era vista por el perro."
    );

    // 3. Reverse synthetic Russian passive (`Книга читается ребёнком.`, `Дом виделся собакой.`)
    //    lowered into multiple analytic targets without reparsing.
    let ru_pass = SentenceAnalysis::read("Книга читается ребёнком.", &ru)
        .expect("reads Russian synthetic passive");
    assert_eq!(
        ru_pass.realize(&ru, &en, &[]).expect("ru->en pres pass"),
        "Book is read by child."
    );
    assert_eq!(
        ru_pass.realize(&ru, &de, &[]).expect("ru->de pres pass"),
        "Buch wird von Kind gelesen."
    );
    assert_eq!(
        ru_pass.realize(&ru, &fr, &[]).expect("ru->fr pres pass"),
        "Livre est lu par enfant."
    );

    // 4. Reverse German `werden` passive (`Das Haus wurde von dem Hund gesehen.`) -> EN & RU.
    let de_pass = SentenceAnalysis::read("Das Haus wurde von dem Hund gesehen.", &de)
        .expect("reads German past passive");
    assert_eq!(
        de_pass.realize(&de, &en, &[]).expect("de->en past pass"),
        "The house was seen by the dog."
    );
    assert_eq!(
        de_pass.realize(&de, &ru, &[]).expect("de->ru past pass"),
        "Дом виделся собакой."
    );
    // Built-in phrase table `("be", "sein")` must not override passive `werden`.
    assert_eq!(
        uast_natural_language::translation::translate_sentence(
            "The house was seen by the dog.",
            &en,
            &de,
            &[],
        )
        .as_deref(),
        Some("Das Haus wurde von dem Hund gesehen.")
    );
}

#[test]
fn wave5_world_languages_bring_builtin_profiles_to_50() {
    assert_eq!(
        LanguageProfile::languages().len(),
        50,
        "Milestone 15 ships 50 built-in language profiles"
    );

    let en = tag("en");
    let ru = tag("ru");
    let ka = tag("ka");
    let hy = tag("hy");
    let kk = tag("kk");
    let uz = tag("uz");
    let sl = tag("sl");
    let lv = tag("lv");
    let is = tag("is");
    let cy = tag("cy");
    let eo = tag("eo");
    let af = tag("af");

    // 1. Georgian (Kartvelian SOV in Mkhedruli script).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &ka, &[])
            .expect("en->ka cop"),
        "სახლი დიდი არის."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &ka, &[])
            .expect("en->ka sov verb"),
        "ძაღლი სახლს ხედავს."
    );
    assert_eq!(
        SentenceAnalysis::read("ძაღლი სახლს ხედავს.", &ka)
            .unwrap()
            .realize(&ka, &en, &[])
            .expect("ka->en"),
        "Dog sees house."
    );

    // 2. Armenian (Armenian script SOV with `։` and suffixed definite `-ը`/`-ն`).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &hy, &[])
            .expect("en->hy cop"),
        "Տունը մեծ է։"
    );
    assert_eq!(
        SentenceAnalysis::read("The dog saw the house.", &en)
            .unwrap()
            .realize(&en, &hy, &[])
            .expect("en->hy sov past"),
        "Շունը տունը տեսավ։"
    );
    assert_eq!(
        SentenceAnalysis::read("Տունը մեծ է։", &hy)
            .unwrap()
            .realize(&hy, &en, &[])
            .expect("hy->en"),
        "The house is big."
    );

    // 3. Kazakh (Turkic SOV in Cyrillic, bare present copula).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &kk, &[])
            .expect("en->kk bare"),
        "Үй үлкен."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &kk, &[])
            .expect("en->kk sov"),
        "Ит үйді көреді."
    );
    assert_eq!(
        SentenceAnalysis::read("Ит үйді көреді.", &kk)
            .unwrap()
            .realize(&kk, &en, &[])
            .expect("kk->en"),
        "Dog sees house."
    );

    // 4. Uzbek (Turkic SOV in Latin, bare present copula).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &uz, &[])
            .expect("en->uz bare"),
        "Uy katta."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &uz, &[])
            .expect("en->uz sov"),
        "It uyni koʻradi."
    );
    assert_eq!(
        SentenceAnalysis::read("It uyni koʻradi.", &uz)
            .unwrap()
            .realize(&uz, &ru, &[])
            .expect("uz->ru"),
        "Собака видит дом."
    );

    // 5. Slovenian (South Slavic SVO, `ne + je -> ni` fusion).
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &sl, &[])
            .expect("en->sl neg cop"),
        "Hiša ni velika."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &sl, &[])
            .expect("en->sl verb"),
        "Pes vidi hišo."
    );
    assert_eq!(
        SentenceAnalysis::read("Hiša ni velika.", &sl)
            .unwrap()
            .realize(&sl, &en, &[])
            .expect("sl->en"),
        "House is not big."
    );

    // 6. Latvian (Baltic SVO, `ne + ir -> nav` & `ne-` verb negation).
    assert_eq!(
        SentenceAnalysis::read("The house is not big.", &en)
            .unwrap()
            .realize(&en, &lv, &[])
            .expect("en->lv neg cop"),
        "Māja nav liela."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog does not see the house.", &en)
            .unwrap()
            .realize(&en, &lv, &[])
            .expect("en->lv neg verb"),
        "Suns neredz māju."
    );
    assert_eq!(
        SentenceAnalysis::read("Suns neredz māju.", &lv)
            .unwrap()
            .realize(&lv, &en, &[])
            .expect("lv->en"),
        "Dog does not see house."
    );

    // 7. Icelandic (North Germanic VO, suffixed definite nouns, `mun` future).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &is, &[])
            .expect("en->is cop"),
        "Húsið er stórt."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &is, &[])
            .expect("en->is fut"),
        "Hundurinn mun sjá húsið."
    );
    assert_eq!(
        SentenceAnalysis::read("Húsið er stórt.", &is)
            .unwrap()
            .realize(&is, &en, &[])
            .expect("is->en"),
        "The house is big."
    );

    // 8. Welsh (Celtic VSO).
    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .unwrap()
            .realize(&en, &cy, &[])
            .expect("en->cy vso"),
        "Gwêl y ci y tŷ."
    );
    assert_eq!(
        SentenceAnalysis::read("Gwêl y ci y tŷ.", &cy)
            .unwrap()
            .realize(&cy, &en, &[])
            .expect("cy->en vso"),
        "The dog sees the house."
    );

    // 9. Esperanto (regular SVO, imperative, future, negation).
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &eo, &[])
            .expect("en->eo fut"),
        "La hundo vidos la domon."
    );
    assert_eq!(
        SentenceAnalysis::read("Read the book!", &en)
            .unwrap()
            .realize(&en, &eo, &[])
            .expect("en->eo imp"),
        "Legu la libron!"
    );

    // 10. Afrikaans (West Germanic SVO, future `sal`, modal `kan`).
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .unwrap()
            .realize(&en, &af, &[])
            .expect("en->af cop"),
        "Die huis is groot."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will see the house.", &en)
            .unwrap()
            .realize(&en, &af, &[])
            .expect("en->af fut"),
        "Die hond sal die huis sien."
    );
    assert_eq!(
        SentenceAnalysis::read("Die hond sal die huis sien.", &af)
            .unwrap()
            .realize(&af, &en, &[])
            .expect("af->en fut"),
        "The dog will see the house."
    );
}
