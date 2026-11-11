use crate::Error;
use crate::mapper::PythonKindMapper;
use uast_core::{SourceLanguage, Tree};

/// The language of the trees [`parse`] makes.
pub const LANGUAGE: &str = "code:python";

/// Reads Python `source` into a lossless tree: every node keeps its grammar
/// kind (`syntax_kind`), field (`syntax_field`) and whether it is named.
pub fn parse(source: &str) -> Result<Tree, Error> {
    let dialect: SourceLanguage = LANGUAGE.parse().map_err(|e| Error {
        line: 0,
        column: 0,
        message: format!("{e:?}"),
    })?;
    uast_treesitter::parse_with(
        tree_sitter_python::LANGUAGE.into(),
        &dialect,
        &PythonKindMapper,
        source,
    )
    .map_err(|message| {
        // "... at line L, column C, byte B: ..."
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
