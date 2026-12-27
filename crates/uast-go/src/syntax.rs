use crate::GoKindMapper;
use crate::error::Error;
use uast_core::{SourceLanguage, Tree};

/// The language of the trees [`parse`] makes.
pub const LANGUAGE: &str = "code:go";

/// Reads Go `source` into a lossless tree: every node keeps its grammar
/// kind, field and whether it is named.
pub fn parse(source: &str) -> Result<Tree, Error> {
    let dialect: SourceLanguage = LANGUAGE
        .parse()
        .map_err(|error| Error::located(0, 0, format!("invalid Go language tag: {error:?}")))?;
    uast_treesitter::parse_with(
        crate::kind_mapper::language(),
        &dialect,
        &GoKindMapper,
        source,
    )
    .map_err(|message| {
        let number = |key: &str| {
            message
                .split(key)
                .nth(1)
                .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|n| n.parse().ok())
                .unwrap_or(0)
        };
        Error {
            line: number("line "),
            column: number("column "),
            message,
        }
    })
}
