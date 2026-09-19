use uast_chumsky::ChumskyParser;
use uast_core::{
    Archive, CharacterOccurrence, Directory, Document, EntryMetadata, ExtendedAttribute,
    FileContent, FileEntry, Language, LanguageFamily, LanguagePath, LanguageTag, LexemeMatch, Link,
    LinkKind, NaturalLanguageAnalysis, Permissions, Speaker, Special, SpecialKind, Spoken, Stream,
    Uast, WordOccurrence, WritingSystem,
};

fn assert_parses(node: &Uast) {
    for source in [
        serde_json::to_string(node).unwrap(),
        serde_json::to_string_pretty(node).unwrap(),
    ] {
        assert_eq!(ChumskyParser::parse(&source).unwrap(), *node);
    }
}

fn archive() -> Uast {
    let mut directory = Directory::new("docs");
    directory
        .children
        .push(FileEntry::text("readme", "hello").into());
    let mut binary = FileEntry::binary("bytes", vec![0, 1, 127, 255]);
    binary.metadata = EntryMetadata {
        size: Some(u64::MAX),
        permissions: Permissions::unix(0o640),
        extended_attributes: vec![ExtendedAttribute {
            name: "user.comment".into(),
            value: vec![0, 255],
        }],
        ..Default::default()
    };
    directory.children.push(binary.into());
    for kind in [LinkKind::Hard, LinkKind::Symbolic] {
        directory.children.push(
            Link {
                name: format!("{kind:?}"),
                metadata: Default::default(),
                kind,
                target: "readme".into(),
            }
            .into(),
        );
    }
    for kind in [
        SpecialKind::Fifo,
        SpecialKind::CharacterDevice,
        SpecialKind::BlockDevice,
        SpecialKind::Socket,
    ] {
        directory.children.push(
            Special {
                name: format!("{kind:?}"),
                metadata: Default::default(),
                kind,
            }
            .into(),
        );
    }
    let mut archive = Archive::new("bundle");
    archive.root.children.push(directory.into());
    Uast::Archive(archive)
}

fn natural_language() -> Uast {
    Uast::NaturalLanguage(NaturalLanguageAnalysis {
        text: Document::new("colour".into()),
        path: Some(LanguagePath {
            family: LanguageFamily::IndoEuropean,
            language: Language {
                name: "English".into(),
                code: LanguageTag("en".into()),
                family: LanguageFamily::IndoEuropean,
                dialects: Vec::new(),
                scripts: Vec::new(),
            },
            dialect: None,
        }),
        words: vec![WordOccurrence {
            word: "colour".into(),
            lexeme: Some(LexemeMatch {
                headword: "color".into(),
                language: LanguageTag("en".into()),
                dialect: Some(LanguageTag("en-GB".into())),
                category: None,
            }),
            characters: vec![CharacterOccurrence {
                character: "c".into(),
                system: Some(WritingSystem::Latin),
                matched: None,
            }],
        }],
    })
}

#[test]
fn parses_archives_with_all_entry_and_content_variants() {
    assert_parses(&archive());
}

#[test]
fn parses_natural_language_with_annotations() {
    assert_parses(&natural_language());
    assert_parses(&Uast::NaturalLanguage(NaturalLanguageAnalysis {
        text: Document::new(String::new()),
        path: None,
        words: Vec::new(),
    }));
}

#[test]
fn preserves_explicit_documents_and_speaker_metadata() {
    assert_parses(&Uast::Document(Document::new(String::new())));
    assert_parses(&Uast::from_text("hello\r\n42\n".into()));
    assert_parses(&Uast::spoken(
        Speaker {
            name: "Alice Smith".into(),
            id: Some("speaker-1".into()),
        },
        vec![archive(), natural_language(), Uast::Empty],
    ));
    assert_parses(&Uast::Stream(Stream::default()));
    assert_parses(&Uast::Stream(
        [archive(), natural_language(), Uast::Empty]
            .into_iter()
            .collect(),
    ));
    assert_eq!(
        ChumskyParser::parse(r#"{"Empty":null}"#).unwrap(),
        Uast::Empty
    );
    assert_eq!(
        ChumskyParser::parse(r#""Empty""#).unwrap(),
        Uast::from_text("Empty".into())
    );
}

#[test]
fn mixes_objects_with_existing_shorthand() {
    for node in [archive(), natural_language()] {
        let json = serde_json::to_string(&node).unwrap();
        assert_eq!(
            ChumskyParser::parse(&format!("[empty, {json}, \"text\",]")).unwrap(),
            Uast::Stream(
                [Uast::Empty, node.clone(), Uast::from_text("text".into())]
                    .into_iter()
                    .collect()
            )
        );
        for source in [format!("@alice {json}"), format!("@alice [{json},]")] {
            assert_eq!(
                ChumskyParser::parse(&source).unwrap(),
                Uast::Spoken(Spoken::new(Speaker::named("alice"), vec![node.clone()]))
            );
        }
        assert_eq!(
            ChumskyParser::parse(&format!("[\u{a0}{json}\u{a0}]")).unwrap(),
            Uast::Stream([node].into_iter().collect())
        );
    }
}

#[test]
fn decodes_json_escapes_and_surrogate_pairs() {
    let source = r#"{"Spoken":{"speaker":{"name":"\u0041\uD83D\uDE00\/\b\f\n\r\t\"\\","id":null},"nodes":["Empty"]}}"#;
    assert_eq!(
        ChumskyParser::parse(source).unwrap(),
        Uast::spoken(
            Speaker::named("A😀/\u{8}\u{c}\n\r\t\"\\"),
            vec![Uast::Empty]
        )
    );
}

#[test]
fn rejects_malformed_json_and_invalid_payloads() {
    for source in [
        "{}",
        r#"{"Unknown":null}"#,
        r#"{"Tree":{}}"#,
        r#"{"Archive":{"name":"missing root"}}"#,
        r#"{"NaturalLanguage":{"text":null,"path":null,"words":[]}}"#,
        r#"{"Stream":{"parts":[empty]}}"#,
        r#"{"Stream":{"parts":[],}}"#,
        r#"{"Stream":{"parts":[]},"Empty":null}"#,
        r#"{"Stream":{"parts":[],"parts":[]}}"#,
        r#"{"Empty":null} garbage"#,
        r#"{"Empty":null} {"Empty":null}"#,
        r#"{"Empty":01}"#,
        r#"{"Empty":1.}"#,
        r#"{"Empty":1e}"#,
        r#"{"Empty":+1}"#,
        r#"{"Empty":NaN}"#,
        r#"{"Empty":"\x20"}"#,
        r#"{"Empty":"\uDE00"}"#,
        r#"{"Empty":"\uD83D"}"#,
        r#"{"Empty":"\uZZZZ"}"#,
        "{\"Empty\":\"line\nbreak\"}",
        "{\"Empty\":\u{a0}null}",
        r#"{"Empty":null"#,
    ] {
        let error = ChumskyParser::parse(source).expect_err(source);
        assert!(!error.is_empty(), "{source}");
    }
}

#[test]
fn validates_trees_inside_every_container() {
    let bad_tree: Uast = serde_json::from_str(r#"{"Tree":{"nodes":[],"root":0}}"#).unwrap();
    let mut directory = Directory::new("nested");
    directory.children.push(
        FileEntry {
            name: "tree".into(),
            metadata: Default::default(),
            content: FileContent::Text(bad_tree.clone()),
        }
        .into(),
    );
    let mut archive = Archive::new("invalid");
    archive.root.children.push(directory.into());
    for node in [
        bad_tree.clone(),
        Uast::Stream([bad_tree.clone()].into_iter().collect()),
        Uast::spoken(Speaker::named("alice"), vec![bad_tree]),
        Uast::Archive(archive),
    ] {
        let json = serde_json::to_string(&node).unwrap();
        for source in [json.clone(), format!("[{json}]"), format!("@alice {json}")] {
            assert!(ChumskyParser::parse(&source).is_err(), "{source}");
        }
    }
}
