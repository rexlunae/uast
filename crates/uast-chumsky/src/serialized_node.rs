use chumsky::prelude::*;
use uast_core::{ArchiveEntry, FileContent, TreeError, Uast};

/// Recognizes JSON with Chumsky, then uses the shared serde schema to build
/// the node without duplicating the model's fields and enum variants.
pub(crate) fn serialized_node<'a>() -> impl Parser<'a, &'a str, Uast, extra::Err<Rich<'a, char>>> {
    just('{')
        .rewind()
        .ignore_then(json_value())
        .to_slice()
        .try_map(|source, span| {
            let node: Uast = serde_json::from_str(source.trim())
                .map_err(|error| Rich::custom(span, error.to_string()))?;
            check_trees(&node).map_err(|error| Rich::custom(span, error.to_string()))?;
            Ok(node)
        })
}

fn json_value<'a>() -> impl Parser<'a, &'a str, (), extra::Err<Rich<'a, char>>> {
    recursive(|value| {
        let escape = just('\\').ignore_then(choice((
            one_of("\"\\/bfnrt").ignored(),
            just('u')
                .ignore_then(
                    any()
                        .filter(|c: &char| c.is_ascii_hexdigit())
                        .repeated()
                        .exactly(4),
                )
                .ignored(),
        )));
        let string = any()
            .filter(|c: &char| *c >= '\u{20}' && *c != '"' && *c != '\\')
            .ignored()
            .or(escape)
            .repeated()
            .delimited_by(just('"'), just('"'))
            .ignored();
        let digits = one_of("0123456789").repeated().at_least(1);
        let integer = just('0').ignored().or(one_of("123456789")
            .then(one_of("0123456789").repeated())
            .ignored());
        let number = just('-')
            .or_not()
            .then(integer)
            .then(just('.').then(digits).or_not())
            .then(
                one_of("eE")
                    .then(one_of("+-").or_not())
                    .then(digits)
                    .or_not(),
            )
            .ignored();
        let array = value
            .clone()
            .separated_by(just(',').padded())
            .delimited_by(just('[').padded(), just(']').padded())
            .ignored();
        let object = string
            .padded()
            .then_ignore(just(':').padded())
            .then(value)
            .separated_by(just(',').padded())
            .delimited_by(just('{').padded(), just('}').padded())
            .ignored();

        choice((
            object,
            array,
            string,
            number,
            just("true").ignored(),
            just("false").ignored(),
            just("null").ignored(),
        ))
        .padded()
    })
}

fn check_trees(node: &Uast) -> Result<(), TreeError> {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        match node {
            Uast::Tree(tree) => tree.check()?,
            Uast::Stream(stream) => pending.extend(&stream.parts),
            Uast::Spoken(spoken) => pending.extend(&spoken.nodes),
            Uast::Archive(archive) => {
                let mut directories = vec![&archive.root];
                while let Some(directory) = directories.pop() {
                    for entry in &directory.children {
                        match entry {
                            ArchiveEntry::Directory(directory) => directories.push(directory),
                            ArchiveEntry::File(file) => {
                                if let FileContent::Text(node) = &file.content {
                                    pending.push(node);
                                }
                            }
                            ArchiveEntry::Link(_) | ArchiveEntry::Special(_) => {}
                        }
                    }
                }
            }
            Uast::Empty | Uast::Document(_) | Uast::NaturalLanguage(_) => {}
        }
    }
    Ok(())
}
