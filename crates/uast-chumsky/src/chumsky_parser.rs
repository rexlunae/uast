use chumsky::prelude::*;
use serde::{Deserialize, Serialize};
use uast_core::{Speaker, Spoken, Uast};

use crate::serialized_node::serialized_node;

/// A parser for the UAST notation, built with the chumsky
/// parser-combinator crate: it parses textual notation directly into
/// `Uast` values.
///
/// The notation is whitespace-insensitive:
///
/// ```text
/// uast   := spoken | stream | atom | object
/// spoken := '@' ident ( stream | atom )      child nodes attributed to a speaker
/// stream := '[' (uast (',' uast)* ','?)? ']'  parts produced in order
/// atom   := 'empty' | string                 `""` and `empty` both parse to Uast::Empty
/// string := '"' (escape | none_of('"', '\\'))* '"', with \n \t \r \" \\ escapes
/// ```
///
/// `object` is the externally tagged JSON representation of a `Uast`, as
/// produced by serde (for example, `{"Stream":{"parts":[]}}`). It supports
/// every envelope variant, including archives, natural-language analyses,
/// and trees with any core or dialect node type, without dropping metadata.
/// Objects can appear anywhere an atom can, including in shorthand streams
/// and speaker children. Their contents use strict JSON rather than shorthand;
/// all contained trees must pass `Tree::check`.
///
/// Quoted strings retain their shorthand meaning: `"Empty"` is a document,
/// not the serde unit variant. Use `empty` or `{"Empty":null}` for that variant.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChumskyParser;

impl ChumskyParser {
    /// Parses the UAST notation into a `Uast`, or reports the parse errors.
    pub fn parse(source: &str) -> Result<Uast, String> {
        let (output, errors) = notation()
            .then_ignore(end())
            .parse(source.trim())
            .into_output_errors();

        match output {
            Some(uast) if errors.is_empty() => Ok(uast),
            _ => Err(errors
                .iter()
                .map(|error| error.to_string())
                .collect::<Vec<_>>()
                .join("\n")),
        }
    }
}

fn notation<'a>() -> impl Parser<'a, &'a str, Uast, extra::Err<Rich<'a, char>>> {
    recursive(|uast| {
        let empty = just("empty").padded().to(Uast::Empty).boxed();
        let string = string_literal().padded().boxed();
        let atom = choice((empty, string, serialized_node().boxed())).boxed();

        let items = uast
            .clone()
            .padded()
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

        choice((spoken, stream, atom)).padded()
    })
}

fn string_literal<'a>() -> impl Parser<'a, &'a str, Uast, extra::Err<Rich<'a, char>>> {
    let escape = just('\\').ignore_then(choice((
        just('"').to('"'),
        just('\\').to('\\'),
        just('n').to('\n'),
        just('t').to('\t'),
        just('r').to('\r'),
    )));

    none_of("\\\"")
        .or(escape)
        .repeated()
        .collect::<Vec<char>>()
        .delimited_by(just('"'), just('"'))
        .map(|characters: Vec<char>| Uast::from_text(characters.into_iter().collect()))
}

fn ident<'a>() -> impl Parser<'a, &'a str, String, extra::Err<Rich<'a, char>>> {
    // Identities exclude every whitespace character (Unicode included) and
    // the notation delimiters, so padding can always terminate them.
    any()
        .filter(|c: &char| !c.is_whitespace() && !",[]@\"".contains(*c))
        .repeated()
        .at_least(1)
        .to_slice()
        .map(ToString::to_string)
}

#[cfg(test)]
mod tests {
    use super::ChumskyParser;
    use uast_core::{Speaker, Spoken, Stream, Uast};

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
}
