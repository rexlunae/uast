//! `macro_rules!`: the program's own macros, expanded by their rules into
//! source text that is then read again, as rustc expands them before it
//! reads the rest.

use std::collections::HashMap;

/// One token tree of a macro's input or rules.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tree {
    Ident(String),
    /// A literal (number, string, character) or a lifetime, as written.
    Literal(String),
    /// A punctuation character; `joint` when the next one follows it with
    /// no space (`::`, `=>`).
    Punct(char, bool),
    Group(char, Vec<Tree>),
}

fn closing(open: char) -> char {
    match open {
        '(' => ')',
        '[' => ']',
        _ => '}',
    }
}

/// Splits `text` into token trees.
pub(crate) fn tokenize(text: &str) -> Result<Vec<Tree>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let trees = trees(&chars, &mut at, None)?;
    Ok(trees)
}

fn trees(c: &[char], at: &mut usize, close: Option<char>) -> Result<Vec<Tree>, String> {
    let mut out = vec![];
    while *at < c.len() {
        let ch = c[*at];
        if ch.is_whitespace() {
            *at += 1;
            continue;
        }
        if ch == '/' && c.get(*at + 1) == Some(&'/') {
            while *at < c.len() && c[*at] != '\n' {
                *at += 1;
            }
            continue;
        }
        if ch == '/' && c.get(*at + 1) == Some(&'*') {
            let mut depth = 0;
            while *at < c.len() {
                if c[*at] == '/' && c.get(*at + 1) == Some(&'*') {
                    depth += 1;
                    *at += 2;
                } else if c[*at] == '*' && c.get(*at + 1) == Some(&'/') {
                    depth -= 1;
                    *at += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    *at += 1;
                }
            }
            continue;
        }
        if Some(ch) == close {
            *at += 1;
            return Ok(out);
        }
        if matches!(ch, '(' | '[' | '{') {
            *at += 1;
            let inner = trees(c, at, Some(closing(ch)))?;
            out.push(Tree::Group(ch, inner));
            continue;
        }
        if matches!(ch, ')' | ']' | '}') {
            return Err(format!("an unmatched `{ch}`"));
        }
        let start = *at;
        // Raw strings and byte strings.
        let raw_start = match (ch, c.get(*at + 1), c.get(*at + 2)) {
            ('r', Some('"' | '#'), _) => Some(*at + 1),
            ('b' | 'c', Some('r'), Some('"' | '#')) => Some(*at + 2),
            _ => None,
        };
        if let Some(mut p) = raw_start {
            let mut hashes = 0;
            while c.get(p) == Some(&'#') {
                hashes += 1;
                p += 1;
            }
            if c.get(p) == Some(&'"') {
                p += 1;
                loop {
                    if p >= c.len() {
                        return Err("an unterminated raw string".into());
                    }
                    if c[p] == '"' && (0..hashes).all(|h| c.get(p + 1 + h) == Some(&'#')) {
                        p += 1 + hashes;
                        break;
                    }
                    p += 1;
                }
                *at = p;
                out.push(Tree::Literal(c[start..p].iter().collect()));
                continue;
            }
        }
        if ch == '"' || (matches!(ch, 'b' | 'c') && c.get(*at + 1) == Some(&'"')) {
            let mut p = if ch == '"' { *at + 1 } else { *at + 2 };
            while p < c.len() && c[p] != '"' {
                if c[p] == '\\' {
                    p += 1;
                }
                p += 1;
            }
            *at = (p + 1).min(c.len());
            out.push(Tree::Literal(c[start..*at].iter().collect()));
            continue;
        }
        if ch == '\'' || (ch == 'b' && c.get(*at + 1) == Some(&'\'')) {
            let q = if ch == '\'' { *at } else { *at + 1 };
            // A character literal, or a lifetime (`'a` with no closing quote).
            let is_char = matches!(
                (c.get(q + 1), c.get(q + 2)),
                (Some('\\'), _) | (Some(_), Some('\''))
            );
            if is_char {
                let mut p = q + 1;
                while p < c.len() && c[p] != '\'' {
                    if c[p] == '\\' {
                        p += 1;
                    }
                    p += 1;
                }
                *at = (p + 1).min(c.len());
            } else {
                let mut p = q + 1;
                while p < c.len() && (c[p].is_alphanumeric() || c[p] == '_') {
                    p += 1;
                }
                *at = p;
            }
            out.push(Tree::Literal(c[start..*at].iter().collect()));
            continue;
        }
        if ch.is_ascii_digit() {
            let mut p = *at;
            while p < c.len()
                && (c[p].is_alphanumeric()
                    || c[p] == '_'
                    || (c[p] == '.' && c.get(p + 1).is_some_and(|d| d.is_ascii_digit())))
            {
                p += 1;
            }
            *at = p;
            out.push(Tree::Literal(c[start..p].iter().collect()));
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let mut p = *at;
            if ch == 'r' && c.get(p + 1) == Some(&'#') {
                p += 2;
            }
            while p < c.len() && (c[p].is_alphanumeric() || c[p] == '_') {
                p += 1;
            }
            *at = p;
            out.push(Tree::Ident(c[start..p].iter().collect()));
            continue;
        }
        *at += 1;
        let joint = c.get(*at).is_some_and(|n| {
            n.is_ascii_punctuation() && !matches!(n, '(' | '[' | '{' | ')' | ']' | '}' | '"' | '\'')
        });
        out.push(Tree::Punct(ch, joint));
    }
    match close {
        Some(c) => Err(format!("a missing `{c}`")),
        None => Ok(out),
    }
}

/// Writes token trees back as source text.
pub(crate) fn render(trees: &[Tree]) -> String {
    let mut out = String::new();
    write(trees, &mut out);
    out
}

fn write(trees: &[Tree], out: &mut String) {
    let mut glued = false;
    for t in trees {
        if !glued && !out.is_empty() && !out.ends_with(['(', '[', '{', ' ']) {
            out.push(' ');
        }
        glued = false;
        match t {
            Tree::Ident(s) | Tree::Literal(s) => out.push_str(s),
            Tree::Punct(p, joint) => {
                out.push(*p);
                glued = *joint;
            }
            Tree::Group(open, inner) => {
                out.push(*open);
                write(inner, out);
                out.push(closing(*open));
            }
        }
    }
}

/// A macro's rules: each a matcher and what it expands into.
#[derive(Debug, Clone)]
pub(crate) struct MacroRules {
    rules: Vec<(Vec<Tree>, Vec<Tree>)>,
}

impl MacroRules {
    /// The rules of `macro_rules! name { body }`, from the body's text
    /// (with its braces).
    pub(crate) fn parse(body: &str) -> Result<Self, String> {
        let trees = tokenize(body)?;
        let inner = match trees.as_slice() {
            [Tree::Group(_, inner)] => inner.clone(),
            _ => trees,
        };
        let mut rules = vec![];
        let mut at = 0;
        while at < inner.len() {
            let Tree::Group(_, matcher) = &inner[at] else {
                return Err("a macro rule without a matcher".into());
            };
            let arrow = matches!(
                (inner.get(at + 1), inner.get(at + 2)),
                (Some(Tree::Punct('=', _)), Some(Tree::Punct('>', _)))
            );
            let Some(Tree::Group(_, body)) = inner.get(at + 3).filter(|_| arrow) else {
                return Err("a macro rule without `=>` and its expansion".into());
            };
            rules.push((matcher.clone(), body.clone()));
            at += 4;
            if matches!(inner.get(at), Some(Tree::Punct(';', _))) {
                at += 1;
            }
        }
        Ok(Self { rules })
    }

    /// What `input` (the invocation's tokens, without their delimiters)
    /// expands into: the first rule that matches.
    pub(crate) fn expand(&self, input: &str) -> Result<String, String> {
        let input = tokenize(input)?;
        for (matcher, body) in &self.rules {
            let mut bindings = Bindings::new();
            if let Some(end) = match_seq(matcher, &input, 0, &mut bindings)
                && end == input.len()
            {
                let mut out = vec![];
                transcribe(body, &bindings, &[], &mut out)?;
                return Ok(render(&out));
            }
        }
        Err("no rule of the macro matches its arguments".into())
    }
}

/// What a fragment variable matched: one match, or (inside a repetition)
/// a match for each time round.
#[derive(Debug, Clone)]
enum Bound {
    One(Vec<Tree>),
    Many(Vec<Bound>),
}

type Bindings = HashMap<String, Bound>;

/// The trees of `input` from `at` that `matcher` matches, and where its
/// match ends.
fn match_seq(matcher: &[Tree], input: &[Tree], at: usize, b: &mut Bindings) -> Option<usize> {
    let mut m = 0;
    let mut at = at;
    while m < matcher.len() {
        match &matcher[m] {
            Tree::Punct('$', _) => match matcher.get(m + 1) {
                // `$name:kind`
                Some(Tree::Ident(name))
                    if matches!(matcher.get(m + 2), Some(Tree::Punct(':', _))) =>
                {
                    let Some(Tree::Ident(kind)) = matcher.get(m + 3) else {
                        return None;
                    };
                    let follow = matcher.get(m + 4);
                    let end = fragment(kind, input, at, follow)?;
                    b.insert(name.clone(), Bound::One(input[at..end].to_vec()));
                    at = end;
                    m += 4;
                }
                // `$( ... ) sep? op`
                Some(Tree::Group('(', inner)) => {
                    let (separator, op, used) = repetition_tail(&matcher[m + 2..]);
                    let follow = matcher.get(m + 2 + used);
                    let mut rounds: Vec<Bindings> = vec![];
                    let mut pos = at;
                    loop {
                        let mut start = pos;
                        if !rounds.is_empty()
                            && let Some(sep) = &separator
                        {
                            if input.get(start) != Some(sep) {
                                break;
                            }
                            start += 1;
                        }
                        // Stop before what follows the repetition.
                        if (rounds.is_empty() || separator.is_none())
                            && let Some(f) = follow
                            && input.get(start) == Some(f)
                            && !inner.first().is_some_and(|i| i == f)
                        {
                            break;
                        }
                        let mut round = Bindings::new();
                        match match_seq(inner, input, start, &mut round) {
                            Some(end) if end > start || separator.is_some() => {
                                rounds.push(round);
                                pos = end;
                            }
                            _ => break,
                        }
                        if op == '?' {
                            break;
                        }
                    }
                    if op == '+' && rounds.is_empty() {
                        return None;
                    }
                    for name in names(inner) {
                        let each = rounds
                            .iter()
                            .map(|r| r.get(&name).cloned().unwrap_or(Bound::Many(vec![])))
                            .collect();
                        b.insert(name, Bound::Many(each));
                    }
                    at = pos;
                    m += 2 + used;
                }
                _ => {
                    if input.get(at) != Some(&matcher[m]) {
                        return None;
                    }
                    at += 1;
                    m += 1;
                }
            },
            Tree::Group(open, inner) => {
                let Some(Tree::Group(o, given)) = input.get(at) else {
                    return None;
                };
                if o != open {
                    return None;
                }
                if match_seq(inner, given, 0, b)? != given.len() {
                    return None;
                }
                at += 1;
                m += 1;
            }
            Tree::Punct(p, _) => {
                if !matches!(input.get(at), Some(Tree::Punct(q, _)) if q == p) {
                    return None;
                }
                at += 1;
                m += 1;
            }
            other => {
                if input.get(at) != Some(other) {
                    return None;
                }
                at += 1;
                m += 1;
            }
        }
    }
    Some(at)
}

/// After `$( ... )`: its separator, if any, its operator, and how many
/// trees those took.
fn repetition_tail(rest: &[Tree]) -> (Option<Tree>, char, usize) {
    let op_of = |t: Option<&Tree>| match t {
        Some(Tree::Punct(c @ ('*' | '+' | '?'), _)) => Some(*c),
        _ => None,
    };
    if let Some(op) = op_of(rest.first()) {
        return (None, op, 1);
    }
    match (rest.first(), op_of(rest.get(1))) {
        (Some(sep), Some(op)) => (Some(unjoint(sep)), op, 2),
        _ => (None, '*', 0),
    }
}

fn unjoint(t: &Tree) -> Tree {
    match t {
        Tree::Punct(c, _) => Tree::Punct(*c, false),
        other => other.clone(),
    }
}

/// The fragment variables a matcher binds.
fn names(matcher: &[Tree]) -> Vec<String> {
    let mut out = vec![];
    for (i, t) in matcher.iter().enumerate() {
        match t {
            Tree::Punct('$', _) => {
                if let (Some(Tree::Ident(n)), Some(Tree::Punct(':', _))) =
                    (matcher.get(i + 1), matcher.get(i + 2))
                {
                    out.push(n.clone());
                }
            }
            Tree::Group(_, inner) => out.extend(names(inner)),
            _ => {}
        }
    }
    out
}

/// Where a fragment of `kind` starting at `at` ends.
fn fragment(kind: &str, input: &[Tree], at: usize, follow: Option<&Tree>) -> Option<usize> {
    let first = input.get(at)?;
    match kind {
        "ident" => matches!(first, Tree::Ident(_)).then_some(at + 1),
        "lifetime" => matches!(first, Tree::Literal(l) if l.starts_with('\'')).then_some(at + 1),
        "literal" => match first {
            Tree::Literal(_) => Some(at + 1),
            Tree::Ident(i) if i == "true" || i == "false" => Some(at + 1),
            Tree::Punct('-', _) => {
                matches!(input.get(at + 1), Some(Tree::Literal(_))).then_some(at + 2)
            }
            _ => None,
        },
        "tt" => Some(at + 1),
        "block" => matches!(first, Tree::Group('{', _)).then_some(at + 1),
        // An expression, type, pattern, path, statement or item: up to what
        // follows it in the rule at the top level (`,`, `;`, `=>`), or the
        // end.
        _ => {
            let mut end = at;
            while end < input.len() {
                if let Some(f) = follow
                    && end > at
                    && same_token(&input[end], f)
                {
                    break;
                }
                // An expression ends at `,`, `;` or `=>`.
                if matches!(kind, "expr" | "ty" | "path" | "pat" | "pat_param")
                    && end > at
                    && matches!(&input[end], Tree::Punct(',' | ';', _))
                {
                    break;
                }
                end += 1;
            }
            (end > at).then_some(end)
        }
    }
}

fn same_token(a: &Tree, b: &Tree) -> bool {
    match (a, b) {
        (Tree::Punct(x, _), Tree::Punct(y, _)) => x == y,
        _ => a == b,
    }
}

/// Writes `body` with each `$name` replaced by what it matched, and each
/// `$( ... )` once for each time its variables matched. `path` is the
/// repetition round, outermost first.
fn transcribe(
    body: &[Tree],
    b: &Bindings,
    path: &[usize],
    out: &mut Vec<Tree>,
) -> Result<(), String> {
    let mut i = 0;
    while i < body.len() {
        match &body[i] {
            Tree::Punct('$', _) => match body.get(i + 1) {
                Some(Tree::Ident(name)) if b.contains_key(name) => {
                    match lookup(b.get(name), path) {
                        Some(trees) => {
                            // An expression stays one, whatever surrounds it.
                            if trees.len() > 1 {
                                out.push(Tree::Group('(', trees));
                            } else {
                                out.extend(trees);
                            }
                        }
                        None => {
                            return Err(format!(
                                "`${name}` repeats at a different depth than it matched"
                            ));
                        }
                    }
                    i += 2;
                }
                Some(Tree::Ident(name)) if name == "crate" => {
                    out.push(Tree::Ident("crate".into()));
                    i += 2;
                }
                Some(Tree::Group('(', inner)) => {
                    let (separator, _, used) = repetition_tail(&body[i + 2..]);
                    let count = rounds(inner, b, path)
                        .ok_or("a repetition with no variable that repeats")?;
                    for round in 0..count {
                        if round > 0
                            && let Some(sep) = &separator
                        {
                            out.push(sep.clone());
                        }
                        let mut inner_path = path.to_vec();
                        inner_path.push(round);
                        transcribe(inner, b, &inner_path, out)?;
                    }
                    i += 2 + used;
                }
                _ => {
                    out.push(body[i].clone());
                    i += 1;
                }
            },
            Tree::Group(open, inner) => {
                let mut nested = vec![];
                transcribe(inner, b, path, &mut nested)?;
                out.push(Tree::Group(*open, nested));
                i += 1;
            }
            other => {
                out.push(other.clone());
                i += 1;
            }
        }
    }
    Ok(())
}

/// What `bound` matched in the round `path`.
fn lookup(bound: Option<&Bound>, path: &[usize]) -> Option<Vec<Tree>> {
    let mut bound = bound?;
    for &round in path {
        match bound {
            Bound::Many(each) => bound = each.get(round)?,
            Bound::One(_) => break,
        }
    }
    match bound {
        Bound::One(trees) => Some(trees.clone()),
        Bound::Many(_) => None,
    }
}

/// How many times a repetition in `body` runs: as many as the variables
/// in it that repeat at this depth matched.
fn rounds(body: &[Tree], b: &Bindings, path: &[usize]) -> Option<usize> {
    let mut found = None;
    for (i, t) in body.iter().enumerate() {
        match t {
            Tree::Punct('$', _) => {
                if let Some(Tree::Ident(name)) = body.get(i + 1) {
                    let mut bound = b.get(name);
                    for &round in path {
                        bound = match bound {
                            Some(Bound::Many(each)) => each.get(round),
                            other => other,
                        };
                    }
                    if let Some(Bound::Many(each)) = bound {
                        found = Some(found.map_or(each.len(), |f: usize| f.max(each.len())));
                    }
                }
                if let Some(Tree::Group(_, inner)) = body.get(i + 1)
                    && let Some(n) = rounds(inner, b, path)
                {
                    found = Some(found.map_or(n, |f: usize| f.max(n)));
                }
            }
            Tree::Group(_, inner) => {
                if let Some(n) = rounds(inner, b, path) {
                    found = Some(found.map_or(n, |f: usize| f.max(n)));
                }
            }
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_by_the_first_rule_that_matches() {
        let rules = MacroRules::parse(
            "{ ($e:expr) => { match $e { Some(e) => e, None => panic!(\"no\") } }; }",
        )
        .unwrap();
        let out = rules.expand("str::from_utf8(&o.stdout).ok()").unwrap();
        let flat: String = out.split_whitespace().collect();
        assert_eq!(
            flat,
            "match(str::from_utf8(&o.stdout).ok()){Some(e)=>e,None=>panic!(\"no\")}"
        );
    }

    #[test]
    fn repetitions_expand_once_for_each_match() {
        let rules =
            MacroRules::parse("{ ($($k:ident = $v:expr),* $(,)?) => { [$(($k, $v)),*] }; }")
                .unwrap();
        let out = rules.expand("a = 1, b = 2 + 3,").unwrap();
        let flat: String = out.split_whitespace().collect();
        assert_eq!(flat, "[(a,1),(b,(2+3))]");
    }
}
