//! Reading line-structured text: verse, in which a line break is content.
//!
//! The prose reader treats a line break as whitespace and splits sentences with
//! UAX #29, which ends a segment at a line break. For verse that reads each line
//! as its own sentence -- and a verse line is usually a fragment, so a consumer
//! that requires complete sentences reports finding no words to translate.
//!
//! ```text
//! 一行目                  the first line
//! 二行目です              the second line
//! 三行目から              from the third line
//! 四行目だ!               it is the fourth!
//! ```
//!
//! The fixture is deliberately synthetic. The verse that prompted this reader
//! was a song, and a test should not depend on, or reproduce, text someone owns:
//! numbered lines carry the same structure -- two runs of lines, white space
//! inside a line, a fragment, an exclamation -- without being anyone's work.
//!
//! Here a `Line` is the unit, its clauses are `Clause`s, and the white space
//! that separates runs of lines is the `Stanza`'s.

use uast_core::{LanguageTag, NodeType};
use uast_natural_language::{DiscourseParser, RealizationAssumption, SentenceAnalysis, TextForm};

fn japanese() -> LanguageTag {
    "ja".parse().expect("a language tag")
}

#[test]
fn nominal_fragments_share_an_analysis_across_targets() {
    let source = japanese();
    let analysis = SentenceAnalysis::read("大きい家", &source).expect("a nominal fragment");
    let root = analysis.analysis.root().unwrap();
    assert_eq!(analysis.analysis.words[root].lemma.as_deref(), Some("家"));
    assert!(
        analysis
            .analysis
            .words
            .iter()
            .any(|word| word.lemma.as_deref() == Some("大きい") && word.head == Some(root))
    );
    let english = analysis
        .realize(
            &source,
            &"en".parse().unwrap(),
            &[
                ("家".into(), "house".into()),
                ("大きい".into(), "big".into()),
            ],
        )
        .unwrap();
    let spanish = analysis
        .realize(
            &source,
            &"es".parse().unwrap(),
            &[
                ("家".into(), "casa".into()),
                ("大きい".into(), "grande".into()),
            ],
        )
        .unwrap();
    assert_eq!(english, "Big house");
    assert_eq!(spanish, "Casa grande");
}

#[test]
fn unsupported_fragment_does_not_translate_partially() {
    assert!(SentenceAnalysis::read("大きい未知家", &japanese()).is_err());
}

#[test]
fn japanese_ordinal_counters_keep_their_ordinal_meaning() {
    let source = japanese();
    let target: LanguageTag = "en".parse().unwrap();
    let mappings = [
        ("一".into(), "one".into()),
        ("二".into(), "two".into()),
        ("行".into(), "line".into()),
        ("日".into(), "day".into()),
    ];
    for (input, expected) in [("一行目", "First line"), ("二日目", "Second day")] {
        let analysis = SentenceAnalysis::read(input, &source).unwrap();
        assert!(analysis.analysis.words.iter().any(|word| {
            word.features
                .iter()
                .any(|feature| feature.to_string() == "NumType=Ord")
        }));
        assert_eq!(
            analysis.realize(&source, &target, &mappings).unwrap(),
            expected
        );
        let indonesian: LanguageTag = "id".parse().unwrap();
        let indonesian_words = [
            ("一".into(), "satu".into()),
            ("二".into(), "dua".into()),
            ("行".into(), "baris".into()),
            ("日".into(), "hari".into()),
        ];
        let expected = if input == "一行目" {
            "Baris pertama"
        } else {
            "Hari kedua"
        };
        assert_eq!(
            analysis
                .realize(&source, &indonesian, &indonesian_words)
                .unwrap(),
            expected
        );
    }
    let predicate = SentenceAnalysis::read("二行目です", &source).unwrap();
    assert!(predicate.realize(&source, &target, &mappings).is_err());
    let mut with_copula = mappings.to_vec();
    with_copula.push(("だ".into(), "be".into()));
    assert_eq!(
        predicate
            .realize_assuming_it(&source, &target, &with_copula)
            .unwrap(),
        (
            "It is the second line".into(),
            vec![RealizationAssumption::SingularItAndDefiniteOrdinal]
        )
    );
    let another = SentenceAnalysis::read("二日目だ!", &source).unwrap();
    assert_eq!(
        another
            .realize_assuming_it(&source, &target, &with_copula)
            .unwrap(),
        (
            "It is the second day!".into(),
            vec![RealizationAssumption::SingularItAndDefiniteOrdinal]
        )
    );
    assert_eq!(
        SentenceAnalysis::read("一行目", &source)
            .unwrap()
            .realize_assuming_it(&source, &target, &with_copula)
            .unwrap(),
        ("First line".into(), vec![])
    );
    let cardinal = SentenceAnalysis::read("二行", &source).unwrap();
    assert!(cardinal.realize(&source, &target, &mappings).is_err());
    assert!(SentenceAnalysis::read("十一行目", &source).is_err());
    let ordinal = SentenceAnalysis::read("一行目", &source).unwrap();
    assert!(ordinal.realize(&source, &source, &[]).is_err());
    assert!(
        ordinal
            .realize(
                &source,
                &"es".parse().unwrap(),
                &[("一".into(), "uno".into()), ("行".into(), "línea".into())],
            )
            .is_err()
    );
}

#[test]
fn nominal_predicate_retains_the_polite_copula_without_inventing_a_subject() {
    let source = japanese();
    let analysis = SentenceAnalysis::read("家です", &source).unwrap();
    let root = analysis.analysis.root().unwrap();
    let copula = analysis
        .analysis
        .words
        .iter()
        .find(|word| word.relation.relation == uast_core::UniversalRelation::Cop)
        .unwrap_or_else(|| panic!("{:?}", analysis.analysis));
    assert_eq!(copula.head, Some(root));
    assert_eq!(copula.lemma.as_deref(), Some("だ"));
    assert!(
        copula
            .features
            .iter()
            .any(|feature| feature.to_string() == "Polite=Form")
    );
    assert!(
        !analysis
            .analysis
            .words
            .iter()
            .any(|word| { word.relation.relation == uast_core::UniversalRelation::Nsubj })
    );
    let result = analysis.realize(
        &source,
        &"en".parse().unwrap(),
        &[("家".into(), "house".into()), ("だ".into(), "be".into())],
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("requires a subject")
    );
}

/// Ten lines in two runs, with the shapes this reader must handle: a line with
/// white space inside it, verbless fragments, an exclamation, and a blank-line
/// break between stanzas.
const VERSE: &str = "一行目\n\
二行目です\n\
三行目から\n\
四行目だ\n\
五行目 に空白\n\
六行目で終わる\n\
\n\
七行目から\n\
八行目まで\n\
九行目も\n\
十行目だ!";

/// Counts the nodes of `kind` in `tree`.
fn count(tree: &uast_core::Tree, kind: NodeType) -> usize {
    tree.pre_order_ids()
        .into_iter()
        .filter(|id| tree.node(*id).node_type == kind)
        .count()
}

/// The visible text of every node of `kind`, in order.
fn texts(tree: &uast_core::Tree, source: &str, kind: NodeType) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|id| tree.node(*id).node_type == kind)
        .map(|id| {
            let span = tree.node(id).span;
            source[span.start as usize..span.end as usize].to_owned()
        })
        .collect()
}

/// Whether the Token leaves' spans tile `source` exactly, which is what
/// losslessness means here (spec 0001 INV-2).
fn tiles(tree: &uast_core::Tree, source: &str) -> bool {
    let mut cursor = 0u64;
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.node_type != NodeType::TOKEN {
            continue;
        }
        if node.span.start != cursor {
            return false;
        }
        cursor = node.span.end;
    }
    cursor == source.len() as u64
}

#[test]
fn verse_lines_are_lines_and_not_sentences() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    // Ten lines of verse, in two runs separated by a blank line.
    assert_eq!(count(&tree, NodeType::LINE), 10);
    assert_eq!(count(&tree, NodeType::STANZA), 2);
    // A line is the unit, so the prose units are absent: nothing claims a line
    // is a sentence, which is the misreading this reader exists to avoid.
    assert_eq!(count(&tree, NodeType::SENTENCE), 0);
    assert_eq!(count(&tree, NodeType::PARAGRAPH), 0);
}

#[test]
fn each_line_holds_its_own_text() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    assert_eq!(
        texts(&tree, VERSE, NodeType::LINE),
        vec![
            "一行目",
            "二行目です",
            "三行目から",
            "四行目だ",
            "五行目 に空白",
            "六行目で終わる",
            "七行目から",
            "八行目まで",
            "九行目も",
            "十行目だ!",
        ]
    );
}

#[test]
fn the_two_stanzas_are_the_two_runs_of_lines() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    let stanzas = texts(&tree, VERSE, NodeType::STANZA);
    assert_eq!(stanzas.len(), 2);
    assert!(stanzas[0].starts_with("一行目"));
    assert!(stanzas[0].ends_with("六行目で終わる"));
    assert!(stanzas[1].starts_with("七行目から"));
}

#[test]
fn reading_verse_is_lossless() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    assert!(tiles(&tree, VERSE), "the leaves must tile the source");
    tree.check().expect("a valid tree");
}

#[test]
fn verse_records_its_form_and_language() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    let root = tree.node(tree.root());
    assert_eq!(
        root.attribute("form"),
        Some(&uast_core::AttributeValue::Text("Verse".into()))
    );
    assert_eq!(
        root.attribute("language"),
        // A bare tag, as for prose: the `natural:` prefix is only for tags
        // that would collide with a legacy grammar name.
        Some(&uast_core::AttributeValue::Text("ja".into()))
    );
}

#[test]
fn a_fragment_is_a_clause_not_a_failed_sentence() {
    // A line with no main verb, and not a defect: a fragment is a clause.
    let tree = DiscourseParser::parse_verse("短い 一行", &japanese()).expect("readable");
    assert_eq!(count(&tree, NodeType::LINE), 1);
    assert_eq!(count(&tree, NodeType::CLAUSE), 1);
    assert_eq!(
        texts(&tree, "短い 一行", NodeType::CLAUSE),
        vec!["短い 一行"]
    );
    // Nothing is reported as an error, because nothing failed.
    assert_eq!(count(&tree, NodeType::ERROR), 0);
}

#[test]
fn a_line_with_two_boundaries_holds_two_clauses() {
    let source = "なぜもっと静かに。好きだよ。";
    let tree = DiscourseParser::parse_verse(source, &japanese()).expect("readable");
    assert_eq!(count(&tree, NodeType::LINE), 1);
    assert_eq!(
        texts(&tree, source, NodeType::CLAUSE),
        vec!["なぜもっと静かに。", "好きだよ。"]
    );
    assert!(tiles(&tree, source));
}

#[test]
fn prose_and_verse_read_the_same_text_differently() {
    // One line ending in a full stop, then another: prose runs them together
    // into sentences across the break, verse keeps the break.
    let source = "四行目だ\n五行目だ";
    let prose = DiscourseParser::parse(source, &japanese()).expect("prose");
    let verse = DiscourseParser::parse_verse(source, &japanese()).expect("verse");
    assert_eq!(count(&prose, NodeType::LINE), 0);
    assert_eq!(count(&prose, NodeType::PARAGRAPH), 1);
    assert_eq!(count(&verse, NodeType::LINE), 2);
    // Both readings are lossless; only their structure differs.
    assert!(tiles(&prose, source));
    assert!(tiles(&verse, source));
}

#[test]
fn trailing_and_leading_blank_lines_belong_to_the_stanza() {
    let source = "\n\n四行目だ\n\n";
    let tree = DiscourseParser::parse_verse(source, &japanese()).expect("readable");
    assert_eq!(count(&tree, NodeType::LINE), 1);
    assert_eq!(texts(&tree, source, NodeType::LINE), vec!["四行目だ"]);
    assert!(tiles(&tree, source));
}

#[test]
fn parse_form_agrees_with_the_named_readers() {
    let form = TextForm::from_name("Verse").expect("Verse is a form");
    assert_eq!(form, TextForm::Verse);
    assert_eq!(form.name(), "Verse");
    assert_eq!(TextForm::default(), TextForm::Prose);
    assert_eq!(TextForm::from_name("Haiku"), None);
    assert!("NotAForm".parse::<TextForm>().is_err());
    let by_form = DiscourseParser::parse_form(VERSE, &japanese(), TextForm::Verse).expect("verse");
    let by_name = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse");
    assert_eq!(
        texts(&by_form, VERSE, NodeType::LINE),
        texts(&by_name, VERSE, NodeType::LINE)
    );
    let prose = DiscourseParser::parse_form(VERSE, &japanese(), TextForm::Prose).expect("prose");
    assert_eq!(count(&prose, NodeType::LINE), 0);
}

#[test]
fn the_new_node_types_name_their_ids() {
    assert_eq!(NodeType::LINE.name(), Some("Line"));
    assert_eq!(NodeType::STANZA.name(), Some("Stanza"));
    assert_eq!(NodeType::from_name("Line"), Some(NodeType::LINE));
    assert_eq!(NodeType::from_name("Stanza"), Some(NodeType::STANZA));
    // They sit in the discourse range, after Emphasis, and stay distinct.
    assert_ne!(NodeType::LINE, NodeType::STANZA);
    assert_ne!(NodeType::LINE, NodeType::SENTENCE);
    assert!(NodeType::LINE.is_core());
}

#[test]
fn every_line_break_ends_a_line_not_only_lf() {
    // UAX #29 and the prose reader count CR, VT, FF, NEL and U+2028 as line
    // breaks, so a verse line ending in one is still a line. Splitting on LF
    // alone merged these pairs into one `Line`.
    for (label, separator) in [
        ("LF", "\n"),
        ("CR", "\r"),
        ("CRLF", "\r\n"),
        ("VT", "\u{0B}"),
        ("FF", "\u{0C}"),
        ("NEL", "\u{85}"),
        ("LS", "\u{2028}"),
    ] {
        let source = format!("一行目{separator}二行目");
        let tree = DiscourseParser::parse_verse(&source, &japanese()).expect("readable");
        assert_eq!(
            texts(&tree, &source, NodeType::LINE),
            vec!["一行目", "二行目"],
            "{label} must end a line"
        );
        assert!(tiles(&tree, &source), "{label} must stay lossless");
    }
}

#[test]
fn a_clause_states_no_kind_it_has_not_established() {
    // `kind` is optional in the core table. Position and punctuation do not
    // decide whether a clause is main, subordinate or relative, so the reader
    // records none rather than guessing one.
    let tree = DiscourseParser::parse_verse("短い 一行", &japanese()).expect("readable");
    let clause = tree
        .pre_order_ids()
        .into_iter()
        .find(|id| tree.node(*id).node_type == NodeType::CLAUSE)
        .expect("a clause");
    assert_eq!(tree.node(clause).attribute("kind"), None);
    tree.check().expect("a valid tree");
}
