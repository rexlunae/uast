//! Regular expressions passed to a regex constructor.

use regex_syntax::ast::{Ast, parse::Parser};
use uast_core::{Tree, TreeBuilder};

use crate::regex_role::RegexRole;
use crate::tiling;

/// Whether `callee` builds a regular expression from its first argument.
pub(crate) fn is_regex_constructor(callee: &str) -> bool {
    let callee = callee.trim();
    let last = callee.rsplit(['.', ':']).next().unwrap_or(callee);
    let module = callee
        .strip_suffix(last)
        .unwrap_or_default()
        .trim_end_matches(['.', ':']);
    let module = module.rsplit(['.', ':']).next().unwrap_or(module);
    match module {
        "re" | "regex" => matches!(
            last,
            "compile"
                | "match"
                | "search"
                | "fullmatch"
                | "sub"
                | "subn"
                | "findall"
                | "finditer"
                | "split"
        ),
        "regexp" => matches!(last, "Compile" | "MustCompile" | "MatchString"),
        "Regex" | "RegexBuilder" | "RegexSet" => matches!(last, "new"),
        "Pattern" => matches!(last, "compile" | "matches"),
        _ => matches!(last, "RegExp" | "regex" | "wregex"),
    }
}

/// `text` read as a regular expression, when it is one.
pub(crate) fn read(text: &str) -> Option<Tree> {
    let ast = Parser::new().parse(text).ok()?;
    let mut builder = TreeBuilder::new();
    let (start, end, body) = node(&mut builder, text, &ast)?;
    let body = if (start, end) == (0, text.len()) {
        body
    } else {
        tiling::group(
            &mut builder,
            text,
            0,
            text.len(),
            RegexRole::Pattern,
            &[(start, end, body)],
        )?
    };
    tiling::finish(builder, body, text, &tiling::grammar("regex"))
}

/// The subtree of one regex node: a group over its sub-expressions, with the
/// operators and delimiters between them as tokens.
fn node(
    builder: &mut TreeBuilder,
    text: &str,
    ast: &Ast,
) -> Option<(usize, usize, uast_core::NodeId)> {
    let span = ast.span();
    let (start, end) = (span.start.offset, span.end.offset);
    let (role, subs): (RegexRole, Vec<&Ast>) = match ast {
        Ast::Empty(_) => (RegexRole::Empty, Vec::new()),
        Ast::Flags(_) => (RegexRole::Flags, Vec::new()),
        Ast::Literal(_) => (RegexRole::Literal, Vec::new()),
        Ast::Dot(_) => (RegexRole::Dot, Vec::new()),
        Ast::Assertion(_) => (RegexRole::Assertion, Vec::new()),
        Ast::ClassUnicode(_) => (RegexRole::UnicodeClass, Vec::new()),
        Ast::ClassPerl(_) => (RegexRole::PerlClass, Vec::new()),
        Ast::ClassBracketed(_) => (RegexRole::BracketedClass, Vec::new()),
        Ast::Repetition(repetition) => (RegexRole::Repetition, vec![&*repetition.ast]),
        Ast::Group(group) => (RegexRole::Group, vec![&*group.ast]),
        Ast::Alternation(alternation) => {
            (RegexRole::Alternation, alternation.asts.iter().collect())
        }
        Ast::Concat(concat) => (RegexRole::Concatenation, concat.asts.iter().collect()),
    };
    if start >= end {
        return None;
    }
    if subs.is_empty() {
        return Some((
            start,
            end,
            tiling::role_token(builder, text, start, end, role)?,
        ));
    }
    let parts: Vec<_> = subs
        .into_iter()
        .filter_map(|sub| {
            // Deep nesting grows the stack instead of being refused.
            stacker::maybe_grow(64 * 1024, 1024 * 1024, || node(builder, text, sub))
        })
        .collect();
    Some((
        start,
        end,
        tiling::group(builder, text, start, end, role, &parts)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::{is_regex_constructor, read};

    #[test]
    fn regex_constructors_are_recognised() {
        for callee in [
            "re.compile",
            "re.sub",
            "regex::Regex::new",
            "Regex::new",
            "RegExp",
            "regexp.MustCompile",
            "Pattern.compile",
        ] {
            assert!(is_regex_constructor(callee), "{callee}");
        }
        for callee in ["print", "os.path.join", "compile", "str.split"] {
            assert!(!is_regex_constructor(callee), "{callee}");
        }
    }

    #[test]
    fn a_pattern_reads_losslessly() {
        let text = r"^(\d+)-([a-z]+|x)*?$";
        let tree = read(text).expect("a regex");
        let leaves: String = tree
            .pre_order_ids()
            .into_iter()
            .map(|id| tree.node(id))
            .filter(|node| node.is_leaf())
            .map(|node| &text[node.span.start as usize..node.span.end as usize])
            .collect();
        assert_eq!(leaves, text);
    }

    #[test]
    fn nodes_carry_their_regex_role() {
        let text = r"^(\d+)-([a-z]+|x)*?$";
        let tree = read(text).expect("a regex");
        let roles: Vec<&str> = tree
            .pre_order_ids()
            .into_iter()
            .filter_map(|id| tree.node(id).attribute("role")?.as_text())
            .collect();
        assert_eq!(
            roles,
            [
                "concatenation",
                "assertion",
                "group",
                "repetition",
                "perl_class",
                "literal",
                "repetition",
                "group",
                "alternation",
                "repetition",
                "bracketed_class",
                "literal",
                "assertion",
            ]
        );
    }
}
