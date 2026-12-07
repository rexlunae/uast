use chumsky::inspector::SimpleState;
use chumsky::prelude::*;
use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeKey, AttributeValue, DialectId, MarkupNode, NodeId, NodeType, Span, Speaker, Spoken,
    TokenKind, TreeBuilder, Uast,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::notation_value::NotationValue;

/// Extra types of the notation: errors are `Rich` spans, and the state is the
/// arena the parenthesized nodes are pushed into.
type Extra<'a> = extra::Full<Rich<'a, char>, SimpleState<TreeBuilder>, ()>;

/// A parser for the UAST notation, built with the chumsky
/// parser-combinator crate: it parses textual notation directly into
/// `Uast` values.
///
/// Two grammars share the notation. The envelope grammar is the historical
/// one; the spine grammar writes spec 0001's nodes as parenthesized forms, and
/// the `(dialect:type …)` escape writes dialect-assigned types.
///
/// ```text
/// uast      := spoken | stream | tree | atom
/// spoken    := '@' ident ( stream | atom )       child nodes attributed to a speaker
/// stream    := '[' (uast (',' uast)* ','?)? ']'  parts produced in order
/// atom      := 'empty' | string                 `""` and `empty` both parse to Uast::Empty
/// string    := '"' (escape | none_of('"', '\\'))* '"', with \n \t \r \" \\ escapes
///
/// tree      := node                             the outermost node must be a Root (PR-1)
/// node      := '(' type attribute* element* ')'
/// type      := ident [ ':' integer ]            a core name, a markup kind, or a dialect id
/// attribute := ident '=' value
/// value     := string | integer | 'true' | 'false' | '@' integer
/// element   := node | string | '_' [ ':' ident ]
/// ```
///
/// A quoted string inside a node is lexed into `Token` children by the same
/// fragment grammar the text layer uses, so `(Group "hi 42")` is a `Group`
/// with a word, a space, and a number. `_` is a `Hole`, and `_ : Name` carries
/// the hole's `expect` attribute. Every completed tree is checked against spec
/// 0001 §6 before it is handed back, so an ill-formed tree is a parse error
/// rather than a value.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChumskyParser;

impl ChumskyParser {
    /// Parses the UAST notation into a `Uast`, or reports the parse errors.
    pub fn parse(source: &str) -> Result<Uast, String> {
        let mut state = SimpleState(TreeBuilder::new());
        let (output, errors) = notation()
            .then_ignore(end())
            .parse_with_state(source, &mut state)
            .into_output_errors();

        let output = match output {
            Some(output) if errors.is_empty() => output,
            _ => {
                return Err(errors
                    .iter()
                    .map(|error| error.to_string())
                    .collect::<Vec<_>>()
                    .join("\n"));
            }
        };

        match output {
            NotationValue::Uast(uast) => Ok(*uast),
            NotationValue::Node(root) => state
                .0
                .finish(root)
                .map(Uast::Tree)
                .map_err(|error| error.to_string()),
        }
    }
}

fn notation<'a>() -> impl Parser<'a, &'a str, NotationValue, Extra<'a>> {
    recursive(|uast| {
        let empty = just("empty").padded().to(Uast::Empty);
        let string = string_literal().padded().boxed();
        let atom = choice((empty, string)).boxed();

        // A stream part is an envelope value, so a spine node cannot be one:
        // a node needs the `Root` that only the outermost `node` can supply.
        let items = uast
            .clone()
            .padded()
            .try_map(|value, span| match value {
                NotationValue::Uast(uast) => Ok(*uast),
                NotationValue::Node(_) => Err(Rich::custom(
                    span,
                    "a spine node cannot be a stream part; wrap it in a Root",
                )),
            })
            .separated_by(just(',').padded())
            .allow_trailing()
            .collect::<Vec<Uast>>();
        let list = items
            .padded()
            .delimited_by(just('[').padded(), just(']').padded())
            .boxed();

        let stream = list
            .clone()
            .map(|parts: Vec<Uast>| Uast::Stream(parts.into_iter().collect()))
            .boxed();

        let spoken = just('@')
            .padded()
            .ignore_then(ident().padded())
            .then(list.or(atom.clone().map(|node| vec![node])))
            .map(|(name, nodes)| Uast::Spoken(Spoken::new(Speaker::named(name), nodes)))
            .boxed();

        choice((
            choice((spoken, stream, atom)).map(|uast| NotationValue::Uast(Box::new(uast))),
            node().map(NotationValue::Node).boxed(),
        ))
        .padded()
    })
}

/// The spine grammar: `node := '(' type attribute* element* ')'`.
///
/// Children are pushed before their parent, so the parser fills the arena
/// bottom-up and each production yields the identifier it pushed.
fn node<'a>() -> impl Parser<'a, &'a str, NodeId, Extra<'a>> {
    recursive(|node| {
        let attributes = attribute().padded().repeated().collect::<Vec<_>>();
        let elements = choice((
            node.clone().map(|id| vec![id]).boxed(),
            token_run().boxed(),
            hole().boxed(),
        ))
        .padded()
        .repeated()
        .collect::<Vec<Vec<NodeId>>>();

        node_type()
            .then(attributes)
            .then(elements)
            .delimited_by(just('(').padded(), just(')').padded())
            .try_map_with(|((node_type, attributes), children), extra| {
                let span = extra.span();
                let children: Vec<NodeId> = children.into_iter().flatten().collect();
                extra
                    .state()
                    .0
                    .push(node_type, to_span(span), attributes, &children)
                    .map_err(|error| Rich::custom(span, error.to_string()))
            })
            .boxed()
    })
}

/// The node's identity: a core spec name, a markup kind name, or
/// `dialect:type_id` for a registry-assigned dialect.
fn node_type<'a>() -> impl Parser<'a, &'a str, NodeType, Extra<'a>> {
    ident()
        .then(just(':').padded().ignore_then(uint()).or_not())
        .padded()
        .try_map(|(name, dialect_type), span| {
            resolve_type(&name, dialect_type).map_err(|message| Rich::custom(span, message))
        })
        .boxed()
}

fn resolve_type(name: &str, dialect_type: Option<u32>) -> Result<NodeType, String> {
    match dialect_type {
        None => NodeType::from_name(name)
            .or_else(|| MarkupNode::from_name(name).map(MarkupNode::node_type))
            .ok_or_else(|| format!("unknown node type {name:?}")),
        Some(type_id) => {
            let dialect: DialectId = name
                .parse()
                .map_err(|_| format!("unknown dialect {name:?}"))?;
            let type_id = u8::try_from(type_id)
                .map_err(|_| format!("type id {type_id} is out of range for dialect {name}"))?;
            Ok(NodeType::dialect(dialect, type_id))
        }
    }
}

/// `attribute := ident '=' value`.
fn attribute<'a>() -> impl Parser<'a, &'a str, (String, AttributeValue), Extra<'a>> {
    ident()
        .then_ignore(just('=').padded())
        .then(value())
        .padded()
        .boxed()
}

/// The four attribute value shapes of spec 0001 §5.3.
fn value<'a>() -> impl Parser<'a, &'a str, AttributeValue, Extra<'a>> {
    let text = string_text().map(AttributeValue::Text).boxed();
    let flag = choice((
        just("true").to(AttributeValue::Flag(true)),
        just("false").to(AttributeValue::Flag(false)),
    ));
    let reference = just('@')
        .padded()
        .ignore_then(uint())
        .map(|index| AttributeValue::NodeRef(NodeId::new(index)))
        .boxed();
    let integer = integer_literal().boxed();

    choice((text, flag, reference, integer)).padded().boxed()
}

/// `element := string`: a quoted literal lexes into `Token` children.
///
/// Each `Token` takes the notation spans of the scalars it covers, so its text
/// is the source slice that produced it. An escape spells one scalar in more
/// than one byte, so a token built from an escape resolves to the escape itself
/// rather than to the character it denotes.
fn token_run<'a>() -> impl Parser<'a, &'a str, Vec<NodeId>, Extra<'a>> {
    string_scalars().try_map_with(|scalars, extra| {
        let literal = extra.span();
        let text: String = scalars.iter().map(|(character, _)| *character).collect();

        // Walk the clusters and the scalars together, so a cluster's span is the
        // span of every scalar it covers, and merge consecutive clusters of one
        // class into one token — the same run the text layer calls a fragment.
        let mut pending = scalars.into_iter();
        let mut next = pending.next();
        let mut runs: Vec<(TokenKind, SimpleSpan)> = Vec::new();
        for (_, cluster) in text.grapheme_indices(true) {
            let mut span: Option<SimpleSpan> = None;
            for _ in 0..cluster.chars().count() {
                let Some((_, scalar)) = next else { break };
                span = Some(match span {
                    Some(current) => SimpleSpan::from(current.start..scalar.end),
                    None => scalar,
                });
                next = pending.next();
            }
            let Some(span) = span else { continue };

            let kind = TokenKind::of_text(cluster);
            match runs.pop() {
                Some((current, current_span)) if current == kind => {
                    runs.push((kind, SimpleSpan::from(current_span.start..span.end)));
                }
                Some(pair) => {
                    runs.push(pair);
                    runs.push((kind, span));
                }
                None => runs.push((kind, span)),
            }
        }

        let mut ids: Vec<NodeId> = Vec::new();
        for (kind, span) in runs {
            let pushed = extra.state().0.push_leaf(
                NodeType::TOKEN,
                to_span(span),
                vec![AttributeKey::Kind.text(kind.as_str())],
            );
            match pushed {
                Ok(id) => ids.push(id),
                Err(error) => return Err(Rich::custom(literal, error.to_string())),
            }
        }
        Ok(ids)
    })
}

/// `element := '_' [ ':' ident ]`: a continuation hole (spec 0001 §9).
fn hole<'a>() -> impl Parser<'a, &'a str, Vec<NodeId>, Extra<'a>> {
    just('_')
        .padded()
        .ignore_then(just(':').padded().ignore_then(ident().padded()).or_not())
        .try_map_with(|expect, extra| {
            let span = extra.span();
            let attributes = match expect {
                Some(expect) => vec![(AttributeKey::Expect.into(), AttributeValue::Text(expect))],
                None => Vec::new(),
            };
            extra
                .state()
                .0
                .push_leaf(NodeType::HOLE, Span::EMPTY, attributes)
                .map(|id| vec![id])
                .map_err(|error| Rich::custom(span, error.to_string()))
        })
}

fn uint<'a>() -> impl Parser<'a, &'a str, u32, Extra<'a>> {
    any()
        .filter(|c: &char| c.is_ascii_digit())
        .repeated()
        .at_least(1)
        .to_slice()
        .try_map(|digits: &str, span| {
            digits
                .parse::<u32>()
                .map_err(|_| Rich::custom(span, format!("{digits:?} is not a number")))
        })
}

fn integer_literal<'a>() -> impl Parser<'a, &'a str, AttributeValue, Extra<'a>> {
    just('-')
        .or_not()
        .then(
            any()
                .filter(|c: &char| c.is_ascii_digit())
                .repeated()
                .at_least(1)
                .to_slice(),
        )
        .to_slice()
        .try_map(|text: &str, span| {
            text.parse::<i64>()
                .map(AttributeValue::Integer)
                .map_err(|_| Rich::custom(span, format!("{text:?} is not an integer")))
        })
}

/// The decoded scalars of a quoted literal, each with the notation span that
/// produced it.
fn string_scalars<'a>() -> impl Parser<'a, &'a str, Vec<(char, SimpleSpan)>, Extra<'a>> {
    let escape = just('\\')
        .ignore_then(choice((
            just('"').to('"'),
            just('\\').to('\\'),
            just('n').to('\n'),
            just('t').to('\t'),
            just('r').to('\r'),
        )))
        .map_with(|character, extra| (character, extra.span()));
    let plain = none_of("\\\"").map_with(|character: char, extra| (character, extra.span()));

    choice((plain, escape))
        .repeated()
        .collect::<Vec<(char, SimpleSpan)>>()
        .delimited_by(just('"'), just('"'))
}

fn string_text<'a>() -> impl Parser<'a, &'a str, String, Extra<'a>> {
    string_scalars().map(|scalars| {
        scalars
            .into_iter()
            .map(|(character, _)| character)
            .collect()
    })
}

fn string_literal<'a>() -> impl Parser<'a, &'a str, Uast, Extra<'a>> {
    string_text().map(Uast::from_text)
}

fn ident<'a>() -> impl Parser<'a, &'a str, String, Extra<'a>> {
    // Identities exclude every whitespace character (Unicode included) and
    // every notation delimiter, so padding can always terminate them.
    any()
        .filter(|c: &char| !c.is_whitespace() && !",[]@\"():=".contains(*c))
        .repeated()
        .at_least(1)
        .to_slice()
        .map(ToString::to_string)
}

fn to_span(span: SimpleSpan) -> Span {
    Span {
        start: span.start as u64,
        end: span.end as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::ChumskyParser;
    use uast_core::{AttributeValue, MarkupNode, NodeType, Span, Speaker, Spoken, Stream, Uast};

    #[test]
    fn parses_documents_from_string_literals() {
        let parsed = ChumskyParser::parse("\"hello, world\"").expect("expected a document");

        let Uast::Document(document) = parsed else {
            panic!("expected a document");
        };
        assert_eq!(document.source, "hello, world");
    }

    #[test]
    fn decodes_string_escapes() {
        let parsed = ChumskyParser::parse("\"a\\nb\\tc\\\"d\\\\\"").expect("expected a document");

        let Uast::Document(document) = parsed else {
            panic!("expected a document");
        };
        assert_eq!(document.source, "a\nb\tc\"d\\");
    }

    #[test]
    fn empty_string_yields_an_empty_uast() {
        let parsed = ChumskyParser::parse("\"\"").expect("expected an empty uast");

        assert_eq!(parsed, Uast::Empty);
    }

    #[test]
    fn empty_keyword_yields_an_empty_uast() {
        let parsed = ChumskyParser::parse("empty").expect("expected an empty uast");

        assert_eq!(parsed, Uast::Empty);
    }

    #[test]
    fn parses_streams_in_production_order() {
        let parsed =
            ChumskyParser::parse("[\"first\", empty, \"third\"]").expect("expected a stream");

        let mut stream = Stream::new();
        stream.push(Uast::from_text("first".to_string()));
        stream.push(Uast::Empty);
        stream.push(Uast::from_text("third".to_string()));

        assert_eq!(parsed, Uast::Stream(stream));
    }

    #[test]
    fn parses_spoken_nodes_with_children() {
        let parsed =
            ChumskyParser::parse("@alice [\"hello\", empty]").expect("expected a spoken node");

        let expected = Uast::Spoken(Spoken::new(
            Speaker::named("alice"),
            vec![Uast::from_text("hello".to_string()), Uast::Empty],
        ));
        assert_eq!(parsed, expected);

        let single = ChumskyParser::parse("@alice \"hi\"").expect("expected a spoken node");
        assert_eq!(
            single,
            Uast::Spoken(Spoken::new(
                Speaker::named("alice"),
                vec![Uast::from_text("hi".to_string())],
            ))
        );
    }

    #[test]
    fn parses_nested_notation() {
        let parsed =
            ChumskyParser::parse("@moderator [[\"inner\", empty], \"outer\", @alice [\"turn\"]]")
                .expect("expected nested notation");

        let Uast::Spoken(spoken) = parsed else {
            panic!("expected a spoken node");
        };
        assert_eq!(spoken.speaker.name, "moderator");
        assert_eq!(spoken.nodes.len(), 3);
    }

    #[test]
    fn allows_trailing_commas_and_surrounding_whitespace() {
        let parsed =
            ChumskyParser::parse("\n  [ \"a\" , empty , ]  \n").expect("expected a stream");

        let mut stream = Stream::new();
        stream.push(Uast::from_text("a".to_string()));
        stream.push(Uast::Empty);

        assert_eq!(parsed, Uast::Stream(stream));
    }

    #[test]
    fn speaker_names_exclude_whitespace() {
        for gap in ["\u{00A0}", "\u{000B}", "\u{000C}"] {
            let parsed = ChumskyParser::parse(&format!("@alice{gap}\"hello\""))
                .expect("expected a spoken node");

            let Uast::Spoken(spoken) = parsed else {
                panic!("expected a spoken node");
            };
            assert_eq!(spoken.speaker.name, "alice");
        }
    }

    #[test]
    fn reports_parse_errors() {
        assert!(ChumskyParser::parse("[\"unterminated\"").is_err());
        assert!(ChumskyParser::parse("\"unterminated").is_err());
        assert!(ChumskyParser::parse("[,]").is_err());
        assert!(ChumskyParser::parse("@ ").is_err());
    }

    #[test]
    fn parses_a_spine_tree_from_parenthesized_nodes() {
        let parsed =
            ChumskyParser::parse("(Root (Group \"hi 42\"))").expect("expected a spine tree");

        let Uast::Tree(tree) = parsed else {
            panic!("expected a spine tree");
        };
        assert_eq!(tree.node(tree.root()).node_type, NodeType::ROOT);
        let body = tree.body().expect("a root has one body");
        assert_eq!(tree.node(body).node_type, NodeType::GROUP);

        let kinds: Vec<&str> = tree
            .node(body)
            .children
            .iter()
            .map(|&child| {
                let node = tree.node(child);
                assert_eq!(node.node_type, NodeType::TOKEN);
                node.attribute("kind")
                    .and_then(AttributeValue::as_text)
                    .expect("every token carries a kind")
            })
            .collect();
        assert_eq!(kinds, ["word", "whitespace", "number"]);
    }

    #[test]
    fn node_spans_come_from_the_notation() {
        let source = "(Root (Group \"hi\"))";
        let Uast::Tree(tree) = ChumskyParser::parse(source).expect("expected a spine tree") else {
            panic!("expected a spine tree");
        };

        let root = tree.node(tree.root());
        assert_eq!(
            root.span,
            Span {
                start: 0,
                end: source.len() as u64
            }
        );
        let body = tree.body().expect("a root has one body");
        assert!(root.span.contains_span(tree.node(body).span));
    }

    #[test]
    fn parses_the_four_attribute_value_shapes() {
        let parsed = ChumskyParser::parse("(Root (Group role=\"body\" n=-7 done=true) \"x\")")
            .expect("expected a spine tree");

        let Uast::Tree(tree) = parsed else {
            panic!("expected a spine tree");
        };
        let body = tree.body().expect("a root has one body");
        let group = tree.node(body);
        assert_eq!(
            group.attribute("role"),
            Some(&AttributeValue::Text("body".to_string()))
        );
        assert_eq!(group.attribute("n"), Some(&AttributeValue::Integer(-7)));
        assert_eq!(group.attribute("done"), Some(&AttributeValue::Flag(true)));
    }

    #[test]
    fn parses_holes_with_and_without_an_expectation() {
        let parsed =
            ChumskyParser::parse("(Root (Group _ : Sentence _))").expect("expected a spine tree");

        let Uast::Tree(tree) = parsed else {
            panic!("expected a spine tree");
        };
        let holes = tree.holes();
        assert_eq!(holes.len(), 2);
        assert_eq!(
            tree.node(holes[0])
                .attribute(uast_core::AttributeKey::Expect),
            Some(&AttributeValue::Text("Sentence".to_string()))
        );
        assert_eq!(
            tree.node(holes[1])
                .attribute(uast_core::AttributeKey::Expect),
            None
        );
        assert!(!tree.is_finished());
    }

    #[test]
    fn resolves_core_markup_and_dialect_type_names() {
        for source in [
            "(Root (Turn role=\"user\" \"hi\"))",
            "(Root (chat:1 role=\"user\" \"hi\"))",
        ] {
            let Uast::Tree(tree) = ChumskyParser::parse(source).expect(source) else {
                panic!("expected a spine tree");
            };
            let body = tree.body().expect("a root has one body");
            assert_eq!(
                tree.node(body).node_type,
                MarkupNode::Turn.node_type(),
                "{source}"
            );
        }

        let Uast::Tree(tree) =
            ChumskyParser::parse("(Root (rust:3 (Name)))").expect("a registry dialect id")
        else {
            panic!("expected a spine tree");
        };
        let body = tree.body().expect("a root has one body");
        assert_eq!(
            tree.node(body).node_type,
            uast_core::NodeType::dialect(uast_core::DialectId::RUST, 3)
        );
    }

    #[test]
    fn quoted_text_is_recoverable_from_the_token_spans() {
        let token_text = |source: &str| {
            let Uast::Tree(tree) = ChumskyParser::parse(source).expect(source) else {
                panic!("expected a spine tree");
            };
            let body = tree.body().expect("a root has one body");
            let token = tree.node(body).children[0];
            let span = tree.node(token).span;
            (
                span,
                source[span.start as usize..span.end as usize].to_string(),
            )
        };

        let (first, first_text) = token_text("(Root (Group \"hi\"))");
        let (second, second_text) = token_text("(Root (Group \"hello\"))");
        assert_eq!(first_text, "hi");
        assert_eq!(second_text, "hello");
        assert_ne!(first, second);
    }

    #[test]
    fn a_node_reference_must_name_an_arena_entry() {
        // Nothing has been pushed at @999, so the tree fails its check.
        assert!(ChumskyParser::parse("(Root (Group ref=@999 _))").is_err());
        // A reference to a node the notation does push is accepted.
        assert!(ChumskyParser::parse("(Root (Group ref=@0 \"hi\"))").is_ok());
    }

    #[test]
    fn rejects_ill_formed_spine_trees() {
        // A tree needs a Root (PR-1).
        assert!(ChumskyParser::parse("(Group \"hi\")").is_err());
        // A Root needs exactly one body child (PR-1).
        assert!(ChumskyParser::parse("(Root)").is_err());
        assert!(ChumskyParser::parse("(Root \"a\" \"b\")").is_err());
        // Leaf types stay leaves (spec 0001 §5.2).
        assert!(ChumskyParser::parse("(Root (Group (Token \"a\") \"b\"))").is_err());
        // Types, values, and dialect ids are typed at the boundary.
        assert!(ChumskyParser::parse("(Root (Nonsense))").is_err());
        assert!(ChumskyParser::parse("(Root (Group n=oops))").is_err());
        assert!(ChumskyParser::parse("(Root (rust:x (Name)))").is_err());
        // A node is not an envelope value, so it cannot be a stream part.
        assert!(ChumskyParser::parse("[(Root \"a\")]").is_err());
    }
}
