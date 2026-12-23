//! Regression tests for Devin Review findings addressed on PR #557.

use uast_core::{FeatureValue, LanguageTag};
use uast_natural_language::{LanguagePack, PackMetadata, PackStore, SentenceAnalysis};

fn lang(tag: &str) -> LanguageTag {
    tag.parse().expect("valid language tag")
}

fn translate_text(from: &str, to: &str, text: &str) -> String {
    let from_tag = lang(from);
    let to_tag = lang(to);
    let analyzed = SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|err| panic!("analyse {from} `{text}` failed: {err:?}"));
    analyzed
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|err| panic!("realize {from}->{to} `{text}` failed: {err:?}"))
}

#[test]
fn pr557_spanish_prohibition_uses_subjunctive() {
    let es = translate_text("en", "es", "Read no book!");
    assert_eq!(es, "No leas ningún libro!");
}

#[test]
fn pr557_japanese_na_adj_copula_negation_resolves_no_det() {
    let ja = lang("ja");
    let en = lang("en");
    let mut ja_pack = LanguagePack::new(PackMetadata {
        name: "JA Quiet".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ja_pack
        .import_omw_tab("01908923-a\tjpn:lemma\t静か\n")
        .expect("ja omw");
    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "EN Quiet".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack
        .import_omw_tab("01908923-a\teng:lemma\tquiet\n")
        .expect("en omw");
    let mut store = PackStore::with_builtins();
    store.add_in_tier(0, ja_pack);
    store.add_in_tier(0, en_pack);

    let translated = store
        .translate_sentence("どの家も静かじゃない。", &ja, &en, &[])
        .expect("realize ja->en");
    assert_eq!(translated, "No house is quiet.");
}

#[test]
fn pr557_french_aucun_rejects_unrestricted_plural_count_noun() {
    let en = lang("en");
    let fr = lang("fr");
    let analyzed = SentenceAnalysis::read("No children read the book.", &en)
        .expect("analyse en plural no_det");
    if let Ok(realized) = analyzed.realize(&en, &fr, &[]) {
        assert!(
            !realized.contains("Aucuns") && !realized.contains("aucuns"),
            "French must not emit unrestricted plural `aucuns`: {realized}"
        );
    }
}

#[test]
fn pr556_english_progressive_which_object_question_and_romance_xcomp_inversion() {
    let en = lang("en");
    let analyzed = SentenceAnalysis::read("Which book is the child reading?", &en)
        .expect("analyse progressive English wh-object question");
    assert_eq!(
        analyzed.realize(&en, &en, &[]).expect("round-trip en"),
        "Which book is the child reading?"
    );

    let fr = translate_text("en", "fr", "Which house does the dog want to see?");
    assert_eq!(fr, "Quelle maison veut voir le chien?");
    let es = translate_text("en", "es", "Which house does the dog want to see?");
    assert_eq!(es, "Qué casa quiere ver el perro?");
}

#[test]
fn pr554_japanese_causative_refuses_unsupported_imperative() {
    let en = lang("en");
    let ja = lang("ja");
    let analyzed =
        SentenceAnalysis::read("Make the dog run!", &en).expect("analyse en causative imp");
    let err = analyzed.realize(&en, &ja, &[]);
    assert!(
        err.is_err(),
        "expected error when lowering imperative causative to Japanese, got: {err:?}"
    );
}

#[test]
fn pr551_japanese_locative_negative_concord_uses_inai() {
    let ja = translate_text("en", "ja", "Nobody is in the house.");
    assert!(
        ja.contains("いない"),
        "expected negative existential `いない` in Japanese locative concord, got: {ja}"
    );
}

#[test]
fn pr547_and_pr537_spanish_estar_future_and_conditional_progressives() {
    assert_eq!(
        translate_text("en", "es", "The child will be tired."),
        "El niño estará cansado."
    );
    assert_eq!(
        translate_text("en", "es", "The child will be reading the book."),
        "El niño estará leyendo el libro."
    );
    assert_eq!(
        translate_text("en", "es", "The child would be reading the book."),
        "El niño estaría leyendo el libro."
    );
}

#[test]
fn pr545_english_contracted_negative_questions_and_period_commands() {
    let en = lang("en");
    let q = SentenceAnalysis::read("Isn't the house big?", &en)
        .expect("analyse contracted negative question");
    assert_eq!(
        q.realize(&en, &lang("es"), &[]).expect("en->es"),
        "La casa no es grande?"
    );

    let cmd = SentenceAnalysis::read("Don't read the book.", &en)
        .expect("analyse period-terminated contracted command");
    assert_eq!(
        cmd.realize(&en, &lang("es"), &[]).expect("en->es"),
        "No leas el libro."
    );
}

#[test]
fn pr535_english_negative_command_go_and_feature_value_sub_known() {
    assert!(FeatureValue::KNOWN.contains(&FeatureValue::SUB));
    assert_eq!(translate_text("ja", "en", "行くな！"), "Do not go!");
}

#[test]
fn pr533_desiderative_scope_tense_and_chinese_refusal() {
    let ja = lang("ja");
    let zh = lang("zh");
    let ja_des =
        SentenceAnalysis::read("私は本を読みたい。", &ja).expect("analyse ja desiderative");
    assert!(
        ja_des.realize(&ja, &zh, &[]).is_err(),
        "Chinese without a desiderative construction must refuse `Mood=Des`"
    );

    let eo = lang("eo");
    let fut_wish =
        SentenceAnalysis::read("Mi volos legi la libron.", &eo).expect("analyse eo future wish");
    assert!(
        fut_wish.realize(&eo, &ja, &[]).is_err(),
        "Japanese synthetic desiderative must refuse future tense rather than lowering to present"
    );

    let en = lang("en");
    let neg_comp = SentenceAnalysis::read("The dog wants not to see the house.", &en)
        .expect("analyse en complement negation");
    assert!(
        neg_comp.realize(&en, &ja, &[]).is_err(),
        "Japanese synthetic desiderative must refuse complement negation scope collapse"
    );
}

#[test]
fn pr532_existential_future_question_inversion_russian_ccomp_and_ja_bare() {
    assert_eq!(
        translate_text("es", "en", "Habrá un perro en el jardín."),
        "There will be a dog in the garden."
    );
    assert_eq!(
        translate_text("es", "en", "¿Habrá un perro en el jardín?"),
        "Will there be a dog in the garden?"
    );
    assert_eq!(
        translate_text("es", "en", "¿Hay un perro en el jardín?"),
        "Is there a dog in the garden?"
    );
    assert_eq!(
        translate_text("en", "es", "Is there a dog in the garden?"),
        "Hay un perro en el jardín?"
    );

    let ru = translate_text(
        "en",
        "ru",
        "The child knows that there is a dog in the garden.",
    );
    assert!(
        ru.contains("что в саду есть собака"),
        "Russian embedded existential must keep `в саду` after `что`, got: {ru}"
    );

    assert_eq!(translate_text("ja", "en", "犬がいる。"), "There is dog.");
}

#[test]
fn pr531_russian_coordinated_possessors_receive_genitive() {
    let ru = translate_text("en", "ru", "The house of the child and the friend is big.");
    assert!(
        ru.contains("ребёнка и друга"),
        "both coordinated Russian possessors must be genitive, got: {ru}"
    );
}

#[test]
fn pr530_directional_spatial_analysis_and_russian_color_cases() {
    assert_eq!(
        translate_text("de", "de", "Der Hund geht hinter das Haus."),
        "Der Hund geht hinter das Haus."
    );
    assert_eq!(
        translate_text("de", "de", "Der Hund geht hinter dem Haus."),
        "Der Hund geht hinter dem Haus."
    );
    assert_eq!(
        translate_text("de", "eo", "Der Hund geht hinter das Haus."),
        "La hundo iras malantaŭ la domon."
    );
    assert_eq!(
        translate_text("de", "de", "Der Hund geht über das Haus."),
        "Der Hund geht über das Haus."
    );
    assert_eq!(
        translate_text("de", "ru", "Das Kind spricht über das Buch."),
        "Ребёнок говорит о книге."
    );

    let ru = translate_text("en", "ru", "I see the red book.");
    assert!(
        ru.contains("красную книгу"),
        "Russian `красный` must inflect for feminine accusative, got: {ru}"
    );
}
