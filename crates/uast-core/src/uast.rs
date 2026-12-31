use crate::{
    Document, Tree, archive::Archive, language::NaturalLanguageAnalysis, speaker::Speaker,
    speaker::Spoken, stream::Stream,
};
use serde::{Deserialize, Serialize};

/// Encoding-agnostic parsed text.
///
/// Encodings live in the outer layers of the model: [`Encoded`](crate::Encoded)
/// carries raw bytes together with their [`Encoding`](crate::Encoding), and
/// decoding happens before a `Uast` is built. The infallible `From`
/// conversions on this type treat bytes as UTF-8 and replace invalid
/// sequences with U+FFFD; prefer [`Encoded::parse`](crate::Encoded::parse)
/// when decoding must be strict and byte-order-mark aware.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Uast {
    Empty,
    Document(Document),
    Archive(Archive),
    NaturalLanguage(NaturalLanguageAnalysis),
    Stream(Stream),
    Tree(Tree),
    Spoken(Spoken<Speaker, Uast>),
}

impl Uast {
    /// Wraps child nodes in the speaker monad, attributing them to
    /// `speaker`.
    pub fn spoken(speaker: Speaker, children: Vec<Uast>) -> Self {
        Self::Spoken(Spoken::new(speaker, children))
    }

    /// Identifies the speaker of this node's children, when the node is
    /// wrapped in the speaker monad.
    pub fn speaker(&self) -> Option<&Speaker> {
        match self {
            Self::Spoken(spoken) => Some(&spoken.speaker),
            _ => None,
        }
    }

    /// Builds a Uast from already-decoded text, such as the output of
    /// [`Encoded::decode`](crate::Encoded::decode).
    pub fn from_text(source: String) -> Self {
        if source.is_empty() {
            return Self::Empty;
        }

        Self::Document(Document::new(source))
    }

    /// Wraps a spine tree (spec 0001) in the envelope. The tree's
    /// well-formedness was established by its builder (spec 0001 §6).
    pub fn from_tree(tree: Tree) -> Self {
        Self::Tree(tree)
    }
}

impl From<&[u8]> for Uast {
    /// Interprets bytes as UTF-8, replacing invalid sequences with U+FFFD.
    /// For strict decoding of any supported encoding, build an
    /// [`Encoded`](crate::Encoded) first and call
    /// [`Encoded::parse`](crate::Encoded::parse).
    fn from(value: &[u8]) -> Self {
        Self::from_text(String::from_utf8_lossy(value).into_owned())
    }
}

impl From<Vec<u8>> for Uast {
    fn from(value: Vec<u8>) -> Self {
        Self::from(value.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::Uast;
    use crate::Document;
    use crate::Fragment;
    use crate::archive::{Archive, ArchiveEntry, Directory, FileEntry};
    use crate::language::{
        CharacterOccurrence, GradedLanguageId, NaturalLanguageAnalysis, WordOccurrence,
        WritingSystem,
    };
    use crate::speaker::Speaker;
    use crate::stream::Stream;
    use crate::{NodeType, Span, TreeBuilder};

    #[test]
    fn uast_holds_hierarchical_archives() {
        let mut docs = Directory::new("docs");
        docs.children
            .push(FileEntry::text("intro.md", "welcome").into());

        let mut root = Directory::new("");
        root.children.push(docs.into());

        let archive = Archive {
            name: "bundle.tar".to_string(),
            root,
        };

        let Uast::Archive(archive) = Uast::Archive(archive) else {
            panic!("expected an archive");
        };

        assert_eq!(archive.name, "bundle.tar");
        assert_eq!(
            archive.entry("docs/intro.md").map(ArchiveEntry::name),
            Some("intro.md")
        );
        assert!(archive.entry("docs").is_some());
        assert!(archive.entry("missing.md").is_none());
    }

    #[test]
    fn uast_holds_natural_language_analyses() {
        let analysis = NaturalLanguageAnalysis {
            text: Document::new("colour".to_string()),
            path: None,
            words: vec![WordOccurrence {
                word: "colour".to_string(),
                lexeme: None,
                characters: vec![CharacterOccurrence {
                    character: "c".to_string(),
                    system: Some(WritingSystem::Latin),
                    matched: None,
                }],
            }],
            hypotheses: Vec::new(),
            fits: GradedLanguageId::from_terms(&[]),
        };

        let Uast::NaturalLanguage(analysis) = Uast::NaturalLanguage(analysis) else {
            panic!("expected a natural language analysis");
        };

        assert_eq!(analysis.words.len(), 1);
        assert_eq!(
            analysis.words[0].characters[0].system,
            Some(WritingSystem::Latin)
        );
        assert_eq!(analysis.text.source, "colour");
    }

    #[test]
    fn uast_holds_streams() {
        let mut stream = Stream::new();
        stream.push(Uast::from_text("chunk".to_string()));
        stream.push(Uast::Empty);

        let Uast::Stream(stream) = Uast::Stream(stream) else {
            panic!("expected a stream");
        };

        assert_eq!(stream.len(), 2);
        assert_eq!(stream.parts[0], Uast::from_text("chunk".to_string()));
        assert_eq!(stream.parts[1], Uast::Empty);
    }

    #[test]
    fn uast_holds_spine_trees() {
        let mut builder = TreeBuilder::new();
        let body = builder
            .push_leaf(NodeType::TOKEN, Span::new(0, 4).expect("span"), Vec::new())
            .expect("token");
        let root = builder
            .push(
                NodeType::ROOT,
                Span::new(0, 4).expect("root span"),
                Vec::new(),
                &[body],
            )
            .expect("root");
        let tree = builder.finish(root).expect("tree");

        let ast = Uast::from_tree(tree.clone());
        let Uast::Tree(inner) = ast.clone() else {
            panic!("expected a spine tree");
        };
        assert_eq!(inner, tree);

        // the whole envelope, spine included, round-trips through serde
        let json = serde_json::to_string(&ast).expect("serialize");
        let decoded = serde_json::from_str::<Uast>(&json).expect("deserialize");
        assert_eq!(decoded, ast);
    }

    #[test]
    fn uast_identifies_speakers_of_child_nodes() {
        let alice = Speaker {
            name: "Alice".to_string(),
            id: Some("alice-1".to_string()),
        };
        let spoken = Uast::spoken(
            alice.clone(),
            vec![Uast::from_text("hello".to_string()), Uast::Empty],
        );

        assert_eq!(
            spoken.speaker().map(|speaker| &speaker.name),
            Some(&"Alice".to_string())
        );

        let Uast::Spoken(spoken) = spoken else {
            panic!("expected a spoken node");
        };
        assert_eq!(spoken.speaker.id, Some("alice-1".to_string()));
        assert_eq!(spoken.nodes.len(), 2);
        assert_eq!(spoken.nodes[0], Uast::from_text("hello".to_string()));

        assert!(Uast::Empty.speaker().is_none());
    }

    #[test]
    fn serde_roundtrips_documents() {
        let ast = Uast::from_text("hello, world\n42".to_string());

        let json = serde_json::to_string(&ast).expect("expected serialization");
        assert!(json.starts_with(r#"{"Document""#));

        let decoded = serde_json::from_str::<Uast>(&json).expect("expected deserialization");
        assert_eq!(decoded, ast);
    }

    #[test]
    fn serde_roundtrips_the_empty_uast() {
        let json = serde_json::to_string(&Uast::Empty).expect("expected serialization");

        assert_eq!(json, r#""Empty""#);
        assert_eq!(
            serde_json::from_str::<Uast>(&json).expect("expected deserialization"),
            Uast::Empty
        );
    }

    #[test]
    fn from_text_builds_empty_uast_for_empty_input() {
        let ast = Uast::from_text(String::new());
        assert_eq!(ast, Uast::Empty);
    }

    #[test]
    fn from_text_preserves_line_structure() {
        let ast = Uast::from_text("hello, world\n42".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(document.source, "hello, world\n42");
        assert_eq!(document.lines.len(), 2);

        assert_eq!(
            document.lines[0].fragments,
            vec![
                Fragment::Word("hello".to_string()),
                Fragment::Symbol(",".to_string()),
                Fragment::Whitespace(" ".to_string()),
                Fragment::Word("world".to_string())
            ]
        );
        assert!(document.lines[0].ends_with_newline);

        assert_eq!(
            document.lines[1].fragments,
            vec![Fragment::Number("42".to_string())]
        );
        assert!(!document.lines[1].ends_with_newline);
    }

    #[test]
    fn from_text_supports_unicode_words() {
        let ast = Uast::from_text("na\u{ef}ve caf\u{e9}".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(
            document.lines[0].fragments,
            vec![
                Fragment::Word("na\u{ef}ve".to_string()),
                Fragment::Whitespace(" ".to_string()),
                Fragment::Word("caf\u{e9}".to_string())
            ]
        );
    }

    #[test]
    fn from_text_handles_crlf_line_endings() {
        let ast = Uast::from_text("alpha\r\nbeta".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(
            document.lines[0].fragments,
            vec![Fragment::Word("alpha".to_string())]
        );
        assert!(document.lines[0].ends_with_newline);
        assert_eq!(
            document.lines[1].fragments,
            vec![Fragment::Word("beta".to_string())]
        );
        assert!(!document.lines[1].ends_with_newline);
    }

    #[test]
    fn from_text_supports_unicode_numbers() {
        let ast = Uast::from_text("\u{967}\u{968}3".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(
            document.lines[0].fragments,
            vec![Fragment::Number("\u{967}\u{968}3".to_string())]
        );
    }

    #[test]
    fn from_text_preserves_trailing_newline_as_empty_line() {
        let ast = Uast::from_text("a\r\n".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(document.lines.len(), 2);
        assert_eq!(
            document.lines[0].fragments,
            vec![Fragment::Word("a".to_string())]
        );
        assert!(document.lines[0].ends_with_newline);
        assert!(document.lines[1].fragments.is_empty());
        assert!(!document.lines[1].ends_with_newline);
    }

    #[test]
    fn from_text_keeps_combining_marks_with_words() {
        let ast = Uast::from_text("e\u{301}".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(
            document.lines[0].fragments,
            vec![Fragment::Word("e\u{301}".to_string())]
        );
    }

    #[test]
    fn from_bytes_decodes_utf8() {
        let ast = Uast::from("na\u{ef}ve caf\u{e9}".as_bytes());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(document.source, "na\u{ef}ve caf\u{e9}");
        assert_eq!(
            document.lines[0].fragments,
            vec![
                Fragment::Word("na\u{ef}ve".to_string()),
                Fragment::Whitespace(" ".to_string()),
                Fragment::Word("caf\u{e9}".to_string())
            ]
        );
    }

    #[test]
    fn from_bytes_replaces_invalid_sequences_with_replacement_characters() {
        let ast = Uast::from([0x61u8, 0xFF, 0x62].as_slice());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(document.source, "a\u{FFFD}b");
    }

    #[test]
    fn from_bytes_builds_empty_uast_for_empty_input() {
        let empty: &[u8] = &[];

        assert_eq!(Uast::from(empty), Uast::Empty);
        assert_eq!(Uast::from(Vec::<u8>::new()), Uast::Empty);
    }

    #[test]
    fn from_vec_and_slice_bytes_build_the_same_uast() {
        let bytes = b"hello 42".to_vec();

        assert_eq!(Uast::from(bytes.clone()), Uast::from(bytes.as_slice()));
    }
}
