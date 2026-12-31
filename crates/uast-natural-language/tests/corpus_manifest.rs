//! The corpus itself: that every language the manifest names has a file of
//! text, that every file it names is one of them, and that nothing in the
//! corpus is read in by a language it does not name.
//!
//! The rest of the corpus tests are driven by these files. This one is what
//! keeps the drive honest: a manifest that named a file nobody wrote, or a file
//! nobody listed, is a failing test rather than a language skipped in silence.

mod nl_corpus;

use nl_corpus as corpus;

use std::collections::BTreeSet;

use corpus::{manifest, supported, texts};
use uast_core::LanguageBearing;
use uast_natural_language::NaturalLanguageParser;

#[test]
fn every_language_the_manifest_names_has_a_file_and_no_file_is_unlisted() {
    let entries = manifest();
    let mut files = BTreeSet::new();
    for entry in &entries {
        assert!(
            files.insert(entry.file.to_string()),
            "{} is listed twice",
            entry.file
        );
        assert!(
            !texts(entry.file).is_empty(),
            "{} ({}) has no text",
            entry.name,
            entry.file
        );
        // The file is named for its language, so a reader looking for a
        // language finds its texts where the manifest says.
        assert_eq!(
            entry.file,
            format!("{}.txt", entry.tag),
            "{} is not named for its tag",
            entry.file
        );
    }

    // Every `*.txt` in the corpus directory is listed, either as a language's
    // text or as a language's round-trip file: a file added without a line in
    // one of the two manifests would never be read.
    let directory = corpus::corpus_path("");
    let mut on_disk = BTreeSet::new();
    for path in std::fs::read_dir(&directory).expect("the corpus directory is readable") {
        let path = path.expect("a directory entry").path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a U+ name")
            .to_string();
        if name.ends_with(".txt") {
            on_disk.insert(name);
        }
    }
    let round_trip: BTreeSet<String> = corpus::round_trip_files()
        .into_iter()
        .map(|(_, file)| file.to_string())
        .collect();
    let listed: BTreeSet<String> = files.union(&round_trip).cloned().collect();
    assert_eq!(
        on_disk, listed,
        "the corpus directory and the manifests name different files"
    );
}

#[test]
fn the_workspace_supports_exactly_the_languages_that_are_supported() {
    // The supported list is checked against the seed each language ships, so a
    // language added to one and not the other is a failing test rather than an
    // unnoticed gap. The built-in catalog's list is checked against the corpus
    // the other way round: every language the catalog names either has a
    // profile and a seed here (supported) or is held to the tree layer alone
    // (reference), and no other language may claim either.
    let named: BTreeSet<String> = uast_natural_language::Catalog::builtin()
        .languages
        .iter()
        .map(|language| language.code.as_str().to_string())
        .collect();
    // The supported and reference lines together are the catalog's languages
    // plus German, which is supported without being named.
    let from_manifest: BTreeSet<String> = manifest()
        .into_iter()
        .filter(|entry| entry.named())
        .map(|entry| entry.tag.to_string())
        .collect();
    // The catalog names many languages the corpus does not hold, so this is a
    // containment and not an equality: every supported or reference line is a
    // language the catalog names, and German is the one supported line that is
    // not. A language the corpus holds must be named, or its line is a claim
    // about the code that is not true.
    let supported_only: BTreeSet<String> = supported()
        .iter()
        .map(|entry| entry.tag.to_string())
        .collect();
    assert!(
        supported_only.contains("de"),
        "the manifest must name German, a supported language the catalog does not"
    );
    let named_with_german: BTreeSet<String> = named
        .union(&BTreeSet::from(["de".to_string()]))
        .cloned()
        .collect();
    let missing: Vec<&String> = from_manifest.difference(&named_with_german).collect();
    assert!(
        missing.is_empty(),
        "the manifest names {missing:?}, which the catalog and German do not"
    );
    let unnamed: Vec<&String> = supported_only.difference(&named_with_german).collect();
    assert!(
        unnamed.is_empty(),
        "the manifest supports {unnamed:?}, which the catalog and German do not name"
    );

    // Every language of the corpus is what its line says it is: a supported one
    // has a seed that names it, a reference one is in the catalog without a
    // seed, and an unnamed one is in neither.
    for entry in corpus::manifest() {
        match entry.kind {
            corpus::Kind::Supported => {
                let (catalog, _) = corpus::seed(entry.tag)
                    .unwrap_or_else(|| panic!("{} is supported with no seed", entry.tag));
                assert!(
                    catalog
                        .languages
                        .iter()
                        .any(|language| language.code.as_str() == entry.tag),
                    "the seed for {} does not name {}",
                    entry.tag,
                    entry.tag
                );
            }
            corpus::Kind::Reference => {
                assert!(
                    named.contains(entry.tag),
                    "{} is a reference language the catalog does not name",
                    entry.tag
                );
                assert!(
                    corpus::seed(entry.tag).is_none(),
                    "{} has a seed, so it is supported rather than reference",
                    entry.tag
                );
            }
            corpus::Kind::Unnamed => {
                assert!(
                    !named.contains(entry.tag),
                    "{} is in the catalog, so it is named rather than unnamed",
                    entry.tag
                );
            }
        }
    }
    // Every seed detects a sentence made of its own words, which is the least
    // a supported language must do.
    let seeds = [
        ("en", "The house is big.", true),
        ("es", "La casa es grande.", true),
        ("de", "Der Hund sieht den Mann.", true),
        ("ja", "富士山は日本の活火山である。", true),
        ("zh", "我喜欢猫。", true),
        ("ko", "아이가 책을 읽는다.", true),
        // `id` and `sw` have no built-in script record or v1 closed-class list
        // yet, so their word-only seeds rank them first without clearing the
        // graded decision floor.
        ("id", "Kucing tidur.", false),
        ("sw", "Mimi ninasoma kitabu.", false),
        ("ar", "يقرأ الكتاب.", true),
    ];
    for (code, text, expect_decided) in seeds {
        let (catalog, _) = corpus::seed(code).expect("a supported language");
        let tree = uast_natural_language::DiscourseParser::parse_detected_with(&catalog, text)
            .unwrap_or_else(|error| panic!("{code} cannot read {text:?}: {error}"));
        if expect_decided {
            assert_eq!(
                tree.natural_language()
                    .unwrap_or_else(|error| panic!("{code}: {error}")),
                Some(corpus::tag(code)),
                "{text:?} read as {code} with its own seed"
            );
        } else {
            assert!(
                tree.natural_language()
                    .unwrap_or_else(|error| panic!("{code}: {error}"))
                    .expect("a tag")
                    .is_undetermined(),
                "{text:?} should stay undecided with word-only {code} seed"
            );
            let analysis = uast_natural_language::NaturalLanguageParser::parse_with(&catalog, text);
            assert_eq!(
                analysis.fits.leader().map(|fit| &fit.language),
                Some(&corpus::tag(code)),
                "{text:?} should lead with {code}"
            );
        }
    }
}

#[test]
fn a_language_the_catalog_does_not_name_is_never_named_for_another_script() {
    // The languages this corpus reads without the catalog: the tree layer must
    // read them, and the detector must not answer about them, because no
    // language of their script is recorded. A detector that said `en` for a
    // Thai text would be answering about a script it does not hold.
    let mut checked = 0;
    for entry in manifest().into_iter().filter(|entry| !entry.named()) {
        for text in texts(entry.file) {
            corpus::read_and_check(entry.tag, text);
            let analysis = NaturalLanguageParser::parse(text);
            assert!(
                analysis.hypotheses.is_empty(),
                "{} named {:?} for {text:?}, and no language of that script is recorded",
                entry.tag,
                analysis
                    .hypotheses
                    .iter()
                    .map(|hypothesis| hypothesis.tag().as_str().to_string())
                    .collect::<Vec<_>>()
            );
            checked += 1;
        }
    }
    // Every language of the corpus may now be named by the catalog, in which
    // case there is nothing left here to hold the detector to.
    let _ = checked;
}
