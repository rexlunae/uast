//! SQL statements written as string literals.

use sqlparser::{dialect::GenericDialect, parser::Parser, tokenizer::Tokenizer};
use uast_core::{Tree, TreeBuilder};

use crate::sql_role::SqlRole;
use crate::tiling;

/// The keywords an SQL statement can open with.
const OPENERS: &[&str] = &[
    "select", "insert", "update", "delete", "create", "drop", "alter", "with", "replace", "pragma",
    "begin", "commit", "rollback", "vacuum", "explain", "merge", "truncate",
];

/// `text` read as SQL: a statement a full SQL parse accepts, as its tokens.
pub(crate) fn read(text: &str) -> Option<Tree> {
    let first = text.split_whitespace().next()?;
    if !OPENERS
        .iter()
        .any(|opener| first.eq_ignore_ascii_case(opener))
    {
        return None;
    }
    let dialect = GenericDialect {};
    Parser::parse_sql(&dialect, text).ok()?;
    let tokens = Tokenizer::new(&dialect, text)
        .tokenize_with_location()
        .ok()?;
    let lines: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    // A token's location is a line and a column in characters, both from 1.
    let offset = |line: u64, column: u64| -> Option<usize> {
        let line_start = *lines.get(usize::try_from(line).ok()?.checked_sub(1)?)?;
        let column = usize::try_from(column).ok()?.checked_sub(1)?;
        Some(
            text[line_start..]
                .char_indices()
                .nth(column)
                .map_or(text.len(), |(i, _)| line_start + i),
        )
    };
    let mut starts: Vec<usize> = tokens
        .iter()
        .filter_map(|token| offset(token.span.start.line, token.span.start.column))
        .collect();
    starts.dedup();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(text.len());
    let mut builder = TreeBuilder::new();
    let mut parts = Vec::new();
    for pair in starts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if start < end {
            parts.push((start, end, tiling::token(&mut builder, text, start, end)?));
        }
    }
    let body = tiling::group(
        &mut builder,
        text,
        0,
        text.len(),
        SqlRole::Statements,
        &parts,
    )?;
    tiling::finish(builder, body, text, &tiling::grammar("sql"))
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn a_query_reads_losslessly() {
        let text = "SELECT name, count(*)\n  FROM users WHERE id = ? -- one\n";
        let tree = read(text).expect("SQL");
        let leaves: String = tree
            .pre_order_ids()
            .into_iter()
            .map(|id| tree.node(id))
            .filter(|node| node.is_leaf())
            .map(|node| &text[node.span.start as usize..node.span.end as usize])
            .collect();
        assert_eq!(leaves, text);
        let body = tree.body().expect("a body");
        assert_eq!(
            tree.node(body).attribute("role").and_then(|r| r.as_text()),
            Some("statements")
        );
        assert!(
            read("Select the file to open").is_none(),
            "prose is not SQL"
        );
    }
}
