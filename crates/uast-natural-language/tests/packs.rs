//! External license-tracked linguistic data packs: importing UniMorph
//! paradigms, CoNLL-U treebanks, and concept-link TSVs into JSON packs that
//! extend detection, analysis, and multi-target realization without recompiling.

use std::path::PathBuf;
use uast_core::{
    Agreement, FeatureName, LanguageTag, Linearization, Rule, Side, UPos, UniversalRelation,
};
use uast_natural_language::{
    CaseMarking, ClauseOrder, LanguagePack, LanguageProfile, NullSubject, NumberFormat,
    Orthography, PackMetadata, PackStore, Predicate,
};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

fn french_profile() -> LanguageProfile {
    let mut rules = vec![
        Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
        Rule::after(UniversalRelation::Amod, 1),
    ];
    rules.extend(LanguageProfile::english().order.rules);
    LanguageProfile {
        order: Linearization::new(rules, Side::After),
        agreement: Agreement::new(
            &[FeatureName::GENDER, FeatureName::NUMBER],
            &[UniversalRelation::Det, UniversalRelation::Amod],
        )
        .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
        suffixes: Vec::new(),
        fusions: Vec::new(),
        relatives: vec!["que".to_string(), "qui".to_string()],
        case: Vec::new(),
        null_subject: NullSubject::when(&["Mood=Imp"]),
        clause_order: ClauseOrder::SubjectFirst,
        case_marking: CaseMarking::None,
        orthography: Orthography::spaced(),
        numbers: NumberFormat::spanish(),
        inflects: ["Number", "Gender", "Tense", "Mood", "Person"]
            .into_iter()
            .map(|name| name.parse().expect("a UD feature name"))
            .collect(),
        predicate: Predicate::Verbal,
        ..LanguageProfile::spanish()
    }
}

#[test]
fn pack_built_from_unimorph_and_concepts_roundtrips_through_disk_and_translates() {
    let fr = tag("fr");
    let mut pack = LanguagePack::new(PackMetadata {
        name: "French Test Pack".to_string(),
        language: fr.clone(),
        version: "0.1.0".to_string(),
        license: "CC-BY-SA-4.0".to_string(),
        source: Some("https://unimorph.github.io/".to_string()),
    })
    .with_profile(french_profile());

    let imported_forms = pack
        .import_unimorph(
            "# French paradigms\n\
             le\tle\tDET;MASC;SG\n\
             le\tla\tDET;FEM;SG\n\
             le\tles\tDET;MASC;PL\n\
             le\tles\tDET;FEM;PL\n\
             maison\tmaison\tN;FEM;SG\n\
             maison\tmaisons\tN;FEM;PL\n\
             être\test\tAUX;IND;PRS;3;SG\n\
             être\tsont\tAUX;IND;PRS;3;PL\n\
             grand\tgrand\tADJ;MASC;SG\n\
             grand\tgrande\tADJ;FEM;SG\n\
             grand\tgrands\tADJ;MASC;PL\n\
             grand\tgrandes\tADJ;FEM;PL\n",
        )
        .expect("imports UniMorph");
    assert_eq!(imported_forms, 12);

    let imported_concepts = pack
        .import_concept_tsv(
            "# Concept links\n\
             le\tuast:definite_article\tDET\n\
             maison\tuast:house\tNOUN\n\
             être\tuast:copula\tAUX\n\
             grand\tuast:big\tADJ\n",
        )
        .expect("imports concepts");
    assert_eq!(imported_concepts, 4);

    let dir: PathBuf = std::env::temp_dir().join(format!(
        "uast-pack-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("fr.json");
    pack.write_file(&path).expect("writes pack JSON");

    let mut store = PackStore::with_builtins();
    assert!(!store.supports_pair(&tag("en"), &fr));
    assert_eq!(store.load_dir(&dir).expect("loads dir"), 1);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(store.supports_pair(&tag("en"), &fr));
    assert!(store.supports_pair(&fr, &tag("de")));

    // Detection now identifies French from the loaded pack.
    assert_eq!(
        store.detect_language("La maison est grande."),
        Some(fr.clone())
    );

    // Bidirectional concept-mediated translation with zero pairwise tables.
    assert_eq!(
        store
            .translate_sentence("The house is big.", &tag("en"), &fr, &[])
            .expect("en -> fr"),
        "La maison est grande."
    );
    assert_eq!(
        store
            .translate_sentence("La maison est grande.", &fr, &tag("en"), &[])
            .expect("fr -> en"),
        "The house is big."
    );
    assert_eq!(
        store
            .translate_sentence("La maison est grande.", &fr, &tag("es"), &[])
            .expect("fr -> es"),
        "La casa es grande."
    );
    assert_eq!(
        store
            .translate_sentence("La maison est grande.", &fr, &tag("de"), &[])
            .expect("fr -> de"),
        "Das Haus ist groß."
    );
}

#[test]
fn pack_extends_existing_russian_language_with_unimorph_and_conllu() {
    let ru = tag("ru");
    let mut pack = LanguagePack::new(PackMetadata {
        name: "Russian Extension".to_string(),
        language: ru.clone(),
        version: "0.1.0".to_string(),
        license: "CC-BY-SA-4.0".to_string(),
        source: None,
    });
    pack.import_unimorph(
        "видеть\tвидел\tV;IND;PST;MASC;SG\n\
         дом\tдома\tN;MASC;NOM;PL\n",
    )
    .expect("imports Russian forms");
    let sentences = pack
        .import_conllu(
            "1\tСобака\tсобака\tNOUN\t_\tGender=Fem|Number=Sing|Case=Nom\t2\tnsubj\t_\t_\n\
             2\tвидела\tвидеть\tVERB\t_\tGender=Fem|Number=Sing|Tense=Past\t0\troot\t_\t_\n\
             3\tдом\tдом\tNOUN\t_\tGender=Masc|Number=Sing|Case=Acc\t2\tobj\t_\t_\n",
        )
        .expect("imports CoNLL-U");
    assert_eq!(sentences, 1);

    let mut store = PackStore::with_builtins();
    store.add(pack);
    // Past tense `saw` into Russian now resolves `видел` from the loaded pack!
    assert_eq!(
        store
            .translate_sentence("saw", &tag("en"), &ru, &[])
            .expect("en past -> ru past via pack"),
        "Видел"
    );
}

#[test]
fn malformed_unimorph_and_concept_tsv_are_rejected_with_errors() {
    let mut pack = LanguagePack::new(PackMetadata {
        name: "Invalid".to_string(),
        language: tag("fr"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    assert!(pack.import_unimorph("only_two\tcolumns").is_err());
    assert!(pack.import_unimorph("a\tb\tN;UNKNOWN_TAG").is_err());
    assert!(pack.import_unimorph("a\tb\tSG;NOM").is_err());
    assert!(pack.import_concept_tsv("only_one_column").is_err());
    assert!(pack.import_concept_tsv("maison\tnot_a_concept").is_err());
}
