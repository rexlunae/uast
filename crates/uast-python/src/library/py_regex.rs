//! Python regular expressions on fancy-regex: Python's syntax rewritten
//! where the engine's differs, so that lookarounds and backreferences
//! work as Python's do.

use crate::library::advancing::Advancing;
use crate::library::format::quote;
use crate::library::pattern_fault::PatternFault;
use fancy_regex::{Regex, RegexBuilder};

/// Each group's span in bytes, or `None` when it took no part.
pub(crate) type Spans = Vec<Option<(usize, usize)>>;

/// A compiled Python pattern.
pub(crate) struct PyRegex {
    regex: Regex,
    /// The pattern in the engine's syntax, flags first, then the body, for
    /// the anchored forms made when first asked for.
    flags_prefix: String,
    body: String,
    /// Matching only where the search starts (`match`), and only the
    /// whole of what is searched from there (`fullmatch`).
    at_start: std::cell::OnceCell<Regex>,
    at_start_whole: std::cell::OnceCell<Regex>,
    /// The search after an empty match.
    advancing: std::cell::OnceCell<Advancing>,
    names: Vec<Option<String>>,
    /// Each group's innermost enclosing group, from the whole match on.
    parents: Vec<Option<usize>>,
}

pub(crate) const IGNORECASE: i128 = 2;
pub(crate) const MULTILINE: i128 = 8;
pub(crate) const DOTALL: i128 = 16;
pub(crate) const VERBOSE: i128 = 64;
pub(crate) const ASCII: i128 = 256;

impl PyRegex {
    /// `source` with Python's `flags`; when `whole`, matching only the
    /// whole of what it is given (for `fullmatch`).
    pub(crate) fn compile(source: &str, flags: i128, whole: bool) -> Result<PyRegex, PatternFault> {
        let (inline, body) = leading_flags(source);
        let mut flags = flags;
        for letter in inline.chars() {
            flags |= match letter {
                'i' => IGNORECASE,
                'm' => MULTILINE,
                's' => DOTALL,
                'x' => VERBOSE,
                'a' => ASCII,
                _ => 0,
            };
        }
        // The flags at the start were read; a fault after them is where
        // it is in the whole pattern.
        let before = source.chars().count() - body.chars().count();
        let translated = translate(body, flags).map_err(|fault| fault.after(before))?;
        let (translated, unnamed) = numbered_by_name(&translated);
        let mut letters = String::new();
        for (bit, letter) in [(IGNORECASE, 'i'), (MULTILINE, 'm'), (DOTALL, 's')] {
            if flags & bit != 0 {
                letters.push(letter);
            }
        }
        let mut pattern = String::new();
        if !letters.is_empty() {
            pattern.push_str(&format!("(?{letters})"));
        }
        if whole {
            pattern.push_str(&format!("(?:{translated})\\z"));
        } else {
            pattern.push_str(&translated);
        }
        let regex =
            engine(&pattern).map_err(|e| format!("cannot compile pattern {source:?}: {e}"))?;
        let names: Vec<Option<String>> = regex
            .capture_names()
            .map(|n| {
                n.filter(|n| unnamed.as_ref().is_none_or(|u| !n.starts_with(u.as_str())))
                    .map(String::from)
            })
            .collect();
        let mut parents = nesting(&pattern);
        parents.resize(names.len(), None);
        let flags_prefix = if letters.is_empty() {
            String::new()
        } else {
            format!("(?{letters})")
        };
        Ok(PyRegex {
            regex,
            flags_prefix,
            body: translated,
            at_start: Default::default(),
            at_start_whole: Default::default(),
            advancing: Default::default(),
            names,
            parents,
        })
    }

    /// The match that starts at byte `pos` of `haystack`, if any, looking
    /// no further on (lookbehinds still see what comes before `pos`); when
    /// `whole`, one that runs to the end of `haystack`.
    pub(crate) fn spans_from(
        &self,
        haystack: &str,
        pos: usize,
        whole: bool,
    ) -> Result<Option<Spans>, String> {
        let (cell, end) = if whole {
            (&self.at_start_whole, "\\z")
        } else {
            (&self.at_start, "")
        };
        let regex = match cell.get() {
            Some(regex) => regex,
            None => {
                let pattern = format!("{}\\G(?:{}){end}", self.flags_prefix, self.body);
                let regex = engine(&pattern)?;
                cell.get_or_init(|| regex)
            }
        };
        spans_from_pos(regex, haystack, pos)
    }

    /// Python's `lastindex`: the group that closed last in a match. Of
    /// the groups that end furthest on, an enclosing group closes after
    /// what it encloses, and a later group after an earlier one.
    pub(crate) fn last_index(&self, spans: &Spans) -> Option<usize> {
        let end = (1..spans.len())
            .filter_map(|n| spans[n].map(|(_, e)| e))
            .max()?;
        let mut last = (1..spans.len())
            .rev()
            .find(|&n| spans[n].is_some_and(|(_, e)| e == end))?;
        let mut at = last;
        while let Some(parent) = self.parents.get(at).copied().flatten() {
            if parent == 0 {
                break;
            }
            if spans[parent].is_some_and(|(_, e)| e == end) {
                last = parent;
            }
            at = parent;
        }
        Some(last)
    }

    /// The first match in `haystack` starting at or after byte `pos`.
    pub(crate) fn spans_at(&self, haystack: &str, pos: usize) -> Result<Option<Spans>, String> {
        spans_from_pos(&self.regex, haystack, pos)
    }

    /// The first match in `haystack` starting at or after byte `pos`
    /// that is not an empty one at `pos`, as Python (3.7 on) searches
    /// after an empty match: the next may start where it is, if it takes
    /// something there. Of the ways the pattern matches at a place, the
    /// first that is not empty at `pos` is taken, as Python's engine
    /// takes it, by going back into the pattern when the match it finds
    /// there is empty.
    pub(crate) fn spans_advancing(
        &self,
        haystack: &str,
        pos: usize,
    ) -> Result<Option<Spans>, String> {
        let advancing = match self.advancing.get() {
            Some(advancing) => advancing,
            None => {
                let pattern = format!("{}(?:{})", self.flags_prefix, self.body);
                let advancing = Advancing::new(&pattern, engine)?;
                self.advancing.get_or_init(|| advancing)
            }
        };
        if let Advancing::Backtracking(regex) = advancing {
            return spans_from_pos(regex, haystack, pos);
        }
        // The pattern's own search, unless what it finds is empty at
        // `pos`; then the first way it takes something there; and when
        // there is none, its search from the next character on.
        let first = self.spans_at(haystack, pos)?;
        if first
            .as_ref()
            .is_none_or(|spans| spans[0] != Some((pos, pos)))
        {
            return Ok(first);
        }
        if let Some(spans) = advancing.taking_at(haystack, pos)? {
            return Ok(Some(spans));
        }
        match haystack[pos..].chars().next() {
            Some(c) => self.spans_at(haystack, pos + c.len_utf8()),
            None => Ok(None),
        }
    }

    /// The number of groups, not counting the whole match.
    pub(crate) fn groups(&self) -> usize {
        self.names.len() - 1
    }

    /// Each group's name, if it has one, from the whole match on.
    pub(crate) fn names(&self) -> &[Option<String>] {
        &self.names
    }
}

/// Each group's span in the first match of `regex` in `haystack` that
/// starts at or after byte `pos`.
fn spans_from_pos(regex: &Regex, haystack: &str, pos: usize) -> Result<Option<Spans>, String> {
    let found = regex
        .captures_from_pos(haystack, pos)
        .map_err(|e| e.to_string())?;
    Ok(found.map(|caps| {
        (0..caps.len())
            .map(|n| caps.get(n).map(|m| (m.start(), m.end())))
            .collect()
    }))
}

/// The engine's regex for `pattern`, with no limit on how far it
/// backtracks: a pattern runs as long as Python's would.
fn engine(pattern: &str) -> Result<Regex, String> {
    RegexBuilder::new(pattern)
        .backtrack_limit(usize::MAX)
        .build()
        .map_err(|e| e.to_string())
}

/// For each capturing group of a pattern in the engine's syntax, from
/// group 1 on (group 0 has none), the capturing group it is inside, or 0.
fn nesting(pattern: &str) -> Vec<Option<usize>> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut parents = vec![None];
    // The open groups: each one's number when it captures.
    let mut open: Vec<Option<usize>> = vec![];
    let mut class = false;
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '\\' => at += 1,
            '[' if !class => {
                class = true;
                // `]` first in a class is itself.
                if chars.get(at + 1) == Some(&'^') {
                    at += 1;
                }
                if chars.get(at + 1) == Some(&']') {
                    at += 1;
                }
            }
            ']' if class => class = false,
            '(' if !class => {
                let rest: String = chars[at + 1..chars.len().min(at + 4)].iter().collect();
                let captures = !rest.starts_with('?')
                    || rest.starts_with("?P<")
                    || (rest.starts_with("?<")
                        && !rest.starts_with("?<=")
                        && !rest.starts_with("?<!"));
                if captures {
                    let parent = open.iter().rev().find_map(|g| *g).unwrap_or(0);
                    parents.push(Some(parent));
                    open.push(Some(parents.len() - 1));
                } else {
                    open.push(None);
                }
            }
            ')' if !class => {
                open.pop();
            }
            _ => {}
        }
        at += 1;
    }
    parents
}

/// A pattern in the engine's syntax with named groups and backreferences
/// by number, which Python allows and the engine does not: every group is
/// named and each `\N` refers to its group by name. Unnamed groups are
/// named with a prefix (given back too) that is nowhere in the pattern, so
/// that no name of the program's starts with it. Other patterns are given
/// back as they are.
fn numbered_by_name(pattern: &str) -> (String, Option<String>) {
    let chars: Vec<char> = pattern.chars().collect();
    // Each group's name by number, from 1, and where backreferences are.
    let mut names: Vec<Option<String>> = vec![];
    let mut has_reference = false;
    let mut class = false;
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '\\' => {
                if !class
                    && chars
                        .get(at + 1)
                        .is_some_and(|c| c.is_ascii_digit() && *c != '0')
                {
                    has_reference = true;
                }
                at += 1;
            }
            '[' if !class => {
                class = true;
                if chars.get(at + 1) == Some(&'^') {
                    at += 1;
                }
                if chars.get(at + 1) == Some(&']') {
                    at += 1;
                }
            }
            ']' if class => class = false,
            '(' if !class => {
                let rest: String = chars[at + 1..].iter().take(3).collect();
                let named = rest.starts_with("?P<")
                    || (rest.starts_with("?<")
                        && !rest.starts_with("?<=")
                        && !rest.starts_with("?<!"));
                if named {
                    let from = at + 1 + if rest.starts_with("?P<") { 3 } else { 2 };
                    let name: String = chars[from..].iter().take_while(|c| **c != '>').collect();
                    names.push(Some(name));
                } else if !rest.starts_with('?') {
                    names.push(None);
                }
            }
            _ => {}
        }
        at += 1;
    }
    if !has_reference || names.iter().all(Option::is_none) {
        return (pattern.to_string(), None);
    }
    let mut prefix = String::from("__group");
    while pattern.contains(&prefix) {
        prefix.push('x');
    }
    let mut out = String::with_capacity(pattern.len() + 16);
    let mut group = 0;
    let mut class = false;
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        match c {
            '\\' => {
                let digits: String = chars[at + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_digit())
                    .take(2)
                    .collect();
                let number: usize = digits.parse().unwrap_or(0);
                if !class && number > 0 && number <= names.len() {
                    let name = names[number - 1]
                        .clone()
                        .unwrap_or_else(|| format!("{prefix}{number}"));
                    out.push_str(&format!("\\k<{name}>"));
                    at += 1 + digits.len();
                    continue;
                }
                out.push(c);
                if let Some(&next) = chars.get(at + 1) {
                    out.push(next);
                }
                at += 2;
                continue;
            }
            '[' if !class => class = true,
            ']' if class => class = false,
            '(' if !class && chars.get(at + 1) != Some(&'?') => {
                group += 1;
                out.push_str(&format!("(?<{prefix}{group}>"));
                at += 1;
                continue;
            }
            '(' if !class => {
                let rest: String = chars[at + 1..].iter().take(3).collect();
                if rest.starts_with("?P<")
                    || (rest.starts_with("?<")
                        && !rest.starts_with("?<=")
                        && !rest.starts_with("?<!"))
                {
                    group += 1;
                }
            }
            _ => {}
        }
        out.push(c);
        at += 1;
    }
    (out, Some(prefix))
}

/// The flags, as Python numbers them, a pattern sets in the flag groups
/// it starts with.
pub(crate) fn inline_flags(source: &str) -> i128 {
    let (letters, _) = leading_flags(source);
    letters
        .chars()
        .map(|letter| match letter {
            'i' => IGNORECASE,
            'L' => 4,
            'm' => MULTILINE,
            's' => DOTALL,
            'u' => 32,
            'x' => VERBOSE,
            'a' => ASCII,
            _ => 0,
        })
        .fold(0, |all, f| all | f)
}

/// The global flags a pattern starts with (`(?ix)`, or several groups of
/// them), and the rest of it.
fn leading_flags(source: &str) -> (String, &str) {
    let mut letters = String::new();
    let mut rest = source;
    while let Some(after) = rest.strip_prefix("(?")
        && let Some(end) = after.find(')')
        && end > 0
        && after[..end].chars().all(|c| "aiLmsux".contains(c))
    {
        letters.push_str(&after[..end]);
        rest = &after[end + 1..];
    }
    (letters, rest)
}

/// The members of `\w`, `\d` or `\s` under ASCII, as written in a class.
fn ascii_set(letter: char) -> &'static str {
    match letter {
        'w' => "0-9A-Za-z_",
        'd' => "0-9",
        _ => " \\t\\n\\r\\x0b\\x0c",
    }
}

/// `\b` under ASCII: between a word character and something else.
const ASCII_BOUNDARY: &str =
    "(?:(?<=[0-9A-Za-z_])(?![0-9A-Za-z_])|(?<![0-9A-Za-z_])(?=[0-9A-Za-z_]))";

/// Whether Python gives `\letter` a meaning: a character or a class of
/// them anywhere, and a place outside a class (`\A`, `\b`, `\B`, `\Z`).
/// In a class `\b` is a backspace and the other places mean nothing.
/// Python refuses any other letter, which the engine might read as one
/// of its own (`\G`, `\K`, `\e`, `\h`).
fn known_escape(letter: char, class: bool) -> bool {
    "abdfnrstvwxDSWuUN".contains(letter) || (!class && "ABZ".contains(letter))
}

/// Python's syntax as fancy-regex reads it: verbose whitespace and
/// comments taken out, characters a Rust class treats as operators
/// escaped, braces that are not repetitions escaped, `\Z` as `\z`, `$`
/// as Python's (before one final newline too), and `(?P=name)` as `\k`.
/// A lone surrogate, which Python strings can hold and Rust's cannot, is
/// left out of a class and matches nothing anywhere else.
fn translate(source: &str, flags: i128) -> Result<String, PatternFault> {
    // Whether whitespace and comments are left out here: all the pattern
    // over, or in a group that says so (`(?x:...)`, `(?-x:...)`), with
    // what it was outside each group open now.
    let mut verbose = flags & VERBOSE != 0;
    let mut outside: Vec<bool> = Vec::new();
    let ascii = flags & ASCII != 0;
    let multiline = flags & MULTILINE != 0;
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len() + 8);
    let mut at = 0;
    let mut class = false;
    // Whether the class just opened, where `]` is itself.
    let mut class_start = false;
    // What the class open now has collected, written out when it closes.
    let mut items = String::new();
    // Whether that class was negated.
    let mut negated = false;
    while at < chars.len() {
        let c = chars[at];
        // In a class, a range is taken whole, so that a member after it
        // is never read as the start of another; and a surrogate (a lone
        // one, or the end of a range) is left out of what the class
        // matches, keeping the rest of a range that only partly covers
        // the surrogates.
        if class && let Some((low, low_end)) = class_member(&chars, at, class_start) {
            let range = (chars.get(low_end) == Some(&'-'))
                .then(|| class_member(&chars, low_end + 1, false))
                .flatten();
            if let Some((high, high_end)) = range {
                if high < low {
                    return Err(format!("bad character range in {source:?}").into());
                }
                if low < 0xD800 {
                    push_range(&mut items, low, high.min(0xD7FF));
                }
                if high > 0xDFFF {
                    push_range(&mut items, low.max(0xE000), high);
                }
                at = high_end;
                class_start = false;
                continue;
            }
            if range.is_none() && is_surrogate(low) {
                at = low_end;
                class_start = false;
                continue;
            }
        }
        if c == '\\' {
            let Some(&next) = chars.get(at + 1) else {
                return Err(format!("bad escape (end of pattern) in {source:?}").into());
            };
            if (next.is_ascii_alphabetic() && !known_escape(next, class))
                || (class && matches!(next, '8' | '9'))
            {
                return Err(PatternFault::at(format!("bad escape \\{next}"), at));
            }
            // `\x`, `\u` and `\U` take two, four and eight hex digits, no
            // fewer (and no braces, which the engine would take).
            let wanted = match next {
                'x' => 2,
                'u' => 4,
                'U' => 8,
                _ => 0,
            };
            let digits = chars[at + 2..]
                .iter()
                .take(wanted)
                .take_while(|c| c.is_ascii_hexdigit())
                .count();
            if digits < wanted {
                let escape: String = chars[at..at + 2 + digits].iter().collect();
                return Err(PatternFault::at(format!("incomplete escape {escape}"), at));
            }
            // A surrogate is no character a Rust string can hold, and so
            // is never in what is searched: anywhere outside a class it
            // matches nothing. (A class drops it above.)
            if !class
                && matches!(next, 'u' | 'U')
                && let Some((codepoint, end)) = unicode_escape(&chars, at)
                && (0xD800..=0xDFFF).contains(&codepoint)
            {
                out.push_str(NEVER);
                at = end;
                continue;
            }
            // An octal escape is the character it numbers.
            if let Some((codepoint, end)) = octal_escape(&chars, at, class) {
                if codepoint > 0o377 {
                    let escape: String = chars[at..end].iter().collect();
                    return Err(format!(
                        "octal escape value {escape} outside of range 0-0o377 in {source:?}"
                    )
                    .into());
                }
                let target = if class { &mut items } else { &mut out };
                target.push_str(&format!("\\x{{{codepoint:X}}}"));
                at = end;
                class_start = false;
                continue;
            }
            // A group's number is one digit or two, and ends there even
            // where verbose whitespace follows (`\1 2` is group 1, then
            // `2`): it is written closed, so that nothing after it can
            // join it, and as the engine reads a group's name, which it
            // takes beside named groups too.
            if !class && next.is_ascii_digit() {
                let end = match chars.get(at + 2) {
                    Some(digit) if digit.is_ascii_digit() => at + 3,
                    _ => at + 2,
                };
                let number: String = chars[at + 1..end].iter().collect();
                out.push_str(&format!("\\k<{number}>"));
                at = end;
                continue;
            }
            match next {
                'Z' if !class => out.push_str("\\z"),
                // Under ASCII, the classes are ASCII's alone.
                'w' | 'd' | 's' if ascii => {
                    let set = ascii_set(next);
                    if class {
                        items.push_str(set);
                    } else {
                        out.push_str(&format!("[{set}]"));
                    }
                }
                'W' | 'D' | 'S' if ascii && !class => {
                    out.push_str(&format!("[^{}]", ascii_set(next.to_ascii_lowercase())));
                }
                'b' if ascii && !class => out.push_str(ASCII_BOUNDARY),
                // Python's \B never matches in an empty string.
                'B' if ascii && !class => {
                    out.push_str(&format!("(?!{ASCII_BOUNDARY})(?!\\A\\z)"));
                }
                'B' if !class => out.push_str("\\B(?!\\A\\z)"),
                _ => {
                    if class {
                        items.push('\\');
                        items.push(next);
                    } else {
                        out.push('\\');
                        out.push(next);
                    }
                }
            }
            at += 2;
            class_start = false;
            continue;
        }
        if class {
            match c {
                ']' if !class_start => {
                    write_class(&mut out, negated, &items);
                    class = false;
                }
                ']' => items.push_str("\\]"),
                '[' | '&' | '~' => {
                    items.push('\\');
                    items.push(c);
                }
                '-' if chars.get(at + 1) == Some(&'-') => items.push_str("\\-"),
                ' ' => items.push_str("\\x20"),
                '#' => items.push_str("\\#"),
                // Only a `^` that opens the class negates it; this one is
                // itself, even if what came before it was dropped.
                '^' => items.push_str("\\^"),
                _ => items.push(c),
            }
            class_start = false;
            at += 1;
            continue;
        }
        match c {
            // Verbose leaves out ASCII whitespace alone, as Python's does.
            ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c' if verbose => {}
            '#' if verbose => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
            }
            '[' => {
                class = true;
                class_start = true;
                items.clear();
                negated = false;
                if chars.get(at + 1) == Some(&'^') {
                    negated = true;
                    at += 1;
                }
            }
            '{' => {
                let end = chars[at..].iter().position(|&c| c == '}').map(|n| at + n);
                let repeat = end.is_some_and(|end| {
                    let inner: String = chars[at + 1..end].iter().collect();
                    let (low, high) = inner.split_once(',').unwrap_or((&inner, "0"));
                    !inner.is_empty()
                        && low.chars().all(|c| c.is_ascii_digit())
                        && high.chars().all(|c| c.is_ascii_digit())
                        && !(low.is_empty() && high.is_empty())
                });
                match end {
                    Some(end) if repeat => {
                        let inner: String = chars[at + 1..end].iter().collect();
                        // `{,n}` is `{0,n}`.
                        if inner.starts_with(',') {
                            out.push_str(&format!("{{0{inner}}}"));
                        } else {
                            out.push_str(&format!("{{{inner}}}"));
                        }
                        at = end;
                    }
                    _ => out.push_str("\\{"),
                }
            }
            '}' => out.push_str("\\}"),
            '$' if !multiline => out.push_str("(?=\\n?\\z)"),
            '(' if chars.get(at + 1) == Some(&'?') => {
                let rest: String = chars[at + 2..].iter().collect();
                if let Some(name) = rest.strip_prefix("P=") {
                    let Some(end) = name.find(')') else {
                        return Err(format!("missing ) in {source:?}").into());
                    };
                    out.push_str(&format!("\\k<{}>", &name[..end]));
                    at += 2 + 2 + name[..end].chars().count();
                } else if rest.starts_with('#') {
                    while at < chars.len() && chars[at] != ')' {
                        at += 1;
                    }
                } else if let Some((on, off)) = scoped_flags(&rest) {
                    // `(?a:...)`, `(?i-s:...)`: the engine's own letters; `a`,
                    // `L` and `u` (which only say how classes read) are left
                    // out, and so is `x`, whose whitespace and comments are
                    // taken out here.
                    outside.push(verbose);
                    if on.contains('x') {
                        verbose = true;
                    }
                    if off.contains('x') {
                        verbose = false;
                    }
                    let engine = |letters: &str| -> String {
                        letters.chars().filter(|c| "ims".contains(*c)).collect()
                    };
                    let (on_letters, off_letters) = (engine(&on), engine(&off));
                    let letters = if off_letters.is_empty() {
                        on_letters
                    } else {
                        format!("{on_letters}-{off_letters}")
                    };
                    out.push_str(&format!("(?{letters}:"));
                    at += 2 + on_len(&rest);
                } else if let Some(name) = rest.strip_prefix("P<")
                    && let Some(end) = name.find('>')
                {
                    // A group's name is read whole, whitespace and all, as
                    // Python reads it, and is an identifier.
                    let group = &name[..end];
                    let mut letters = group.chars();
                    let identifier = letters
                        .next()
                        .is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
                        && letters.all(unicode_ident::is_xid_continue);
                    if !identifier {
                        let message = match group.is_empty() {
                            true => "missing group name".to_string(),
                            false => format!("bad character in group name {}", quote(group)),
                        };
                        return Err(PatternFault::at(message, at + 4));
                    }
                    outside.push(verbose);
                    out.push_str(&format!("(?P<{group}>"));
                    at += 2 + 2 + group.chars().count();
                } else {
                    outside.push(verbose);
                    out.push_str("(?");
                    at += 1;
                }
            }
            '(' => {
                outside.push(verbose);
                out.push('(');
            }
            ')' => {
                if let Some(was) = outside.pop() {
                    verbose = was;
                }
                out.push(')');
            }
            _ => out.push(c),
        }
        at += 1;
    }
    // A class left open is the engine's to refuse, as it was.
    if class {
        out.push('[');
        if negated {
            out.push('^');
        }
        out.push_str(&items);
    }
    Ok(out)
}

/// What matches nothing: no character is both whitespace and not.
const NEVER: &str = "[^\\s\\S]";

/// What a class collected, once it has closed: a class with nothing left
/// in it matches nothing, or everything when it was negated, as Rust's
/// classes cannot be empty.
fn write_class(out: &mut String, negated: bool, items: &str) {
    if items.is_empty() {
        out.push_str(if negated { "[\\s\\S]" } else { NEVER });
        return;
    }
    out.push('[');
    if negated {
        out.push('^');
    }
    out.push_str(items);
    out.push(']');
}

fn is_surrogate(codepoint: u32) -> bool {
    (0xD800..=0xDFFF).contains(&codepoint)
}

/// `low-high` written into a class, as codepoints the engine reads.
fn push_range(items: &mut String, low: u32, high: u32) {
    if low == high {
        items.push_str(&format!("\\x{{{low:X}}}"));
    } else {
        items.push_str(&format!("\\x{{{low:X}}}-\\x{{{high:X}}}"));
    }
}

/// The single character a class member at `chars[at]` stands for, and
/// where it ends, when it is one that can be a range's end: a literal
/// character, or a `\x`, `\u`, `\U`, control or punctuation escape.
/// `]` counts only where the class has just opened.
fn class_member(chars: &[char], at: usize, class_start: bool) -> Option<(u32, usize)> {
    let c = *chars.get(at)?;
    if c == ']' && !class_start {
        return None;
    }
    if c != '\\' {
        return Some((c as u32, at + 1));
    }
    let next = *chars.get(at + 1)?;
    match next {
        'u' | 'U' => unicode_escape(chars, at),
        'x' => {
            let digits = chars.get(at + 2..at + 4)?;
            if !digits.iter().all(char::is_ascii_hexdigit) {
                return None;
            }
            let digits: String = digits.iter().collect();
            u32::from_str_radix(&digits, 16)
                .ok()
                .map(|codepoint| (codepoint, at + 4))
        }
        '0'..='7' => octal_escape(chars, at, true).filter(|(codepoint, _)| *codepoint <= 0o377),
        'a' => Some((7, at + 2)),
        'f' => Some((0xC, at + 2)),
        'n' => Some((0xA, at + 2)),
        'r' => Some((0xD, at + 2)),
        't' => Some((9, at + 2)),
        'v' => Some((0xB, at + 2)),
        c if !c.is_ascii_alphanumeric() => Some((c as u32, at + 2)),
        _ => None,
    }
}

/// The octal escape at `chars[at]`, which is a backslash: its codepoint,
/// and where its digits end. In a class any one to three octal digits are
/// one; outside, `\0` with up to two more, or three octal digits, are, and
/// other digits name a group.
fn octal_escape(chars: &[char], at: usize, class: bool) -> Option<(u32, usize)> {
    let digits = chars[at + 1..]
        .iter()
        .take(3)
        .take_while(|c| ('0'..='7').contains(*c))
        .count();
    if digits == 0 || (!class && chars[at + 1] != '0' && digits < 3) {
        return None;
    }
    let end = at + 1 + digits;
    let text: String = chars[at + 1..end].iter().collect();
    u32::from_str_radix(&text, 8)
        .ok()
        .map(|codepoint| (codepoint, end))
}

/// The `\u` or `\U` escape at `chars[at]`, which is a backslash: its
/// codepoint, and where its digits end.
fn unicode_escape(chars: &[char], at: usize) -> Option<(u32, usize)> {
    let width = match chars.get(at + 1)? {
        'u' => 4,
        'U' => 8,
        _ => return None,
    };
    let end = at + 2 + width;
    let digits = chars.get(at + 2..end)?;
    if !digits.iter().all(char::is_ascii_hexdigit) {
        return None;
    }
    let digits: String = digits.iter().collect();
    u32::from_str_radix(&digits, 16)
        .ok()
        .map(|codepoint| (codepoint, end))
}

/// The letters a scoped group's flags turn on and off (`a`, `i-s`), when
/// `rest` (what follows `(?`) starts with them and a `:`.
fn scoped_flags(rest: &str) -> Option<(String, String)> {
    let end = rest.find(':')?;
    let flags = &rest[..end];
    let (on, off) = flags.split_once('-').unwrap_or((flags, ""));
    let valid = on.chars().all(|c| "aiLmsux".contains(c))
        && off.chars().all(|c| "imsx".contains(c))
        && !(on.is_empty() && off.is_empty());
    valid.then(|| (on.to_string(), off.to_string()))
}

/// How many characters of `rest` the scoped flags and their `:` take.
fn on_len(rest: &str) -> usize {
    rest.find(':').map_or(0, |end| rest[..end].chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(pattern: &str, flags: i128, haystack: &str) -> Option<(usize, usize)> {
        let regex = PyRegex::compile(pattern, flags, false).expect("compiles");
        regex
            .spans_at(haystack, 0)
            .expect("runs")
            .and_then(|s| s[0])
    }

    #[test]
    fn after_an_empty_match_the_next_takes_something_or_starts_later() {
        let advancing = |pattern: &str, haystack: &str, pos: usize| {
            let regex = PyRegex::compile(pattern, 0, false).expect("compiles");
            let spans = regex.spans_advancing(haystack, pos).expect("runs");
            spans.and_then(|s| s[0])
        };
        // The way of matching that takes something at the place is taken
        // over the one before it that takes nothing.
        assert_eq!(advancing(r"(?=b)|b", "abc", 1), Some((1, 2)));
        assert_eq!(advancing(r"a*?", "aa", 0), Some((0, 1)));
        // Where nothing but the empty match is there, the next place's
        // may be empty.
        assert_eq!(advancing(r"x*", "ab", 0), Some((1, 1)));
        assert_eq!(advancing(r"\b", "ab cd", 2), Some((3, 3)));
        assert_eq!(advancing(r"x*", "ab", 2), None);
        // Groups are where the way taken put them.
        let regex = PyRegex::compile(r"(|a)(a?)", 0, false).expect("compiles");
        let spans = regex.spans_advancing("aa", 0).expect("runs");
        assert_eq!(spans, Some(vec![Some((0, 1)), Some((0, 0)), Some((0, 1))]));
    }

    #[test]
    fn a_long_match_after_an_empty_one_is_found_without_going_back_into_it() {
        // `|.*` matches nothing first; the way that takes something runs
        // over every character, further than the engine can go back.
        let haystack = "a".repeat(1_000_050);
        let regex = PyRegex::compile(r"|.*", 0, false).expect("compiles");
        let spans = regex.spans_advancing(&haystack, 0).expect("runs");
        assert_eq!(spans.and_then(|s| s[0]), Some((0, 1_000_050)));
    }

    #[test]
    fn many_groups_after_an_empty_match_take_little_memory() {
        // The way that takes something is found without the groups, and
        // the groups then in that match alone, so that a pattern with
        // thousands of them keeps no table of them for each state.
        let pattern = format!("|{}", "(a)".repeat(2500));
        let regex = PyRegex::compile(&pattern, 0, false).expect("compiles");
        let spans = regex.spans_advancing("!", 0).expect("runs");
        assert_eq!(spans.and_then(|s| s[0]), Some((1, 1)));
        let haystack = "a".repeat(2500);
        let spans = regex.spans_advancing(&haystack, 0).expect("runs");
        let spans = spans.expect("matches");
        assert_eq!(spans[0], Some((0, 2500)));
        assert_eq!(spans[1], Some((0, 1)));
        assert_eq!(spans[2500], Some((2499, 2500)));
    }

    #[test]
    fn a_long_match_after_an_empty_one_keeps_its_groups_last_places() {
        // Every record sets every group again: the groups are found over
        // the whole match with the engine whose memory does not grow with
        // how often they are set.
        let pattern = format!("|(?:{}x\n)+", "([A-Z]?)".repeat(50));
        let regex = PyRegex::compile(&pattern, 0, false).expect("compiles");
        let haystack = "x\n".repeat(3000);
        let spans = regex.spans_advancing(&haystack, 0).expect("runs");
        let spans = spans.expect("matches");
        assert_eq!(spans[0], Some((0, 6000)));
        assert_eq!(spans[1], Some((5998, 5998)));
        assert_eq!(spans[50], Some((5998, 5998)));
    }

    #[test]
    fn a_verbose_group_leaves_out_its_own_whitespace_and_comments() {
        assert_eq!(first("(?x:a # \\Q [ \n b)c", 0, "abc"), Some((0, 3)));
        assert_eq!(first("(?x)a(?-x: b)", 0, "a b"), Some((0, 3)));
        assert_eq!(first("(?x: a | (?-x: b))", 0, " b"), Some((0, 2)));
        // After the group, `#` is itself, and what follows it is read.
        assert_eq!(first("(?x:a)#b", 0, "a#b"), Some((0, 3)));
        let fault = |pattern: &str| PyRegex::compile(pattern, 0, false).err();
        assert_eq!(
            fault(r"(?x:a)# \Q"),
            Some(PatternFault::at(r"bad escape \Q".into(), 8))
        );
        // A group's number ends where it is written, whitespace after it
        // or not.
        assert_eq!(first(r"(?x:(a)\1 2)", 0, "aa2"), Some((0, 3)));
        assert_eq!(first(r"(a)\1 2", VERBOSE, "aa2"), Some((0, 3)));
        // Only ASCII whitespace is left out.
        assert_eq!(first("(?x:a\u{a0}b)", 0, "a\u{a0}b"), Some((0, 4)));
        // A group's name is read whole, and is an identifier.
        assert_eq!(
            fault("(?x:(?P<a b>x))"),
            Some(PatternFault::at(
                "bad character in group name 'a b'".into(),
                8
            ))
        );
        assert_eq!(
            fault("(?P<>x)"),
            Some(PatternFault::at("missing group name".into(), 4))
        );
    }

    #[test]
    fn escapes_python_gives_no_meaning_are_refused_where_they_are() {
        let fault = |pattern: &str| PyRegex::compile(pattern, 0, false).err();
        let at = |message: &str, position: usize| Some(PatternFault::at(message.into(), position));
        assert_eq!(fault(r"\G"), at(r"bad escape \G", 0));
        assert_eq!(fault(r"(?i)a\K"), at(r"bad escape \K", 5));
        assert_eq!(fault(r"[a\Z]"), at(r"bad escape \Z", 2));
        assert_eq!(fault(r"[\8]"), at(r"bad escape \8", 1));
        assert_eq!(fault(r"x\x{41}"), at(r"incomplete escape \x", 1));
        assert_eq!(fault(r"\u12"), at(r"incomplete escape \u12", 0));
        // A sign is no hex digit, in a class too.
        assert_eq!(fault(r"[\x+1-\x09]"), at(r"incomplete escape \x", 1));
        assert_eq!(fault(r"[\u+123]"), at(r"incomplete escape \u", 1));
        for known in [r"\A\b\B\Z", r"[\b\d\D\s\S\w\W]", r"\a\f\n\r\t\v\x41\u00e9"] {
            assert_eq!(fault(known), None, "{known}");
        }
    }

    #[test]
    fn verbose_classes_keep_their_hash_and_spaces() {
        assert_eq!(first(r"(?x) a [#] b  # comment", 0, "a#b"), Some((0, 3)));
        assert_eq!(first(r"[ ]x", VERBOSE, " x"), Some((0, 2)));
    }

    #[test]
    fn lookarounds_and_backreferences_work() {
        assert_eq!(first(r"(?<!\.)ab", 0, ".ab ab"), Some((4, 6)));
        assert_eq!(first(r"a(?=b)", 0, "ac ab"), Some((3, 4)));
        assert_eq!(
            first(r"(?P<q>['\x22]).*?(?P=q)", 0, "x 'y' z"),
            Some((2, 5))
        );
    }

    #[test]
    fn inline_flags_add_up_and_ascii_keeps_to_ascii() {
        assert_eq!(first(r"(?i)(?m)a", 0, "A"), Some((0, 1)));
        assert_eq!(first(r"\w", ASCII, "é"), None);
        assert_eq!(first(r"\w+", 0, "é"), Some((0, 2)));
        assert_eq!(first(r"(?a)\bx\b", 0, "éx x"), Some((2, 3)));
        assert_eq!(first(r"\bx", 0, "éx x"), Some((4, 5)));
        assert_eq!(first(r"[\d.]+", ASCII, "a١2.5"), Some((3, 6)));
        assert_eq!(first(r"\B", ASCII, " x  "), Some((0, 0)));
        assert_eq!(first(r"\B", ASCII, ""), None);
        assert_eq!(first(r"\B", 0, ""), None);
        assert_eq!(first(r"\B", 0, "ab"), Some((1, 1)));
    }

    #[test]
    fn the_last_group_is_the_one_that_closed_last() {
        let last = |pattern: &str, haystack: &str| {
            let regex = PyRegex::compile(pattern, 0, false).expect("compiles");
            let spans = regex.spans_at(haystack, 0).expect("runs").expect("matches");
            regex.last_index(&spans)
        };
        assert_eq!(last(r"(?P<a>x(y))|(?P<b>z)", "xy"), Some(1));
        assert_eq!(last(r"(a)(b)", "ab"), Some(2));
        assert_eq!(last(r"(a)()", "a"), Some(2));
        assert_eq!(last(r"(a())", "a"), Some(1));
        assert_eq!(last(r"[(](a)", "(a"), Some(1));
        assert_eq!(last(r"a", "a"), None);
    }

    #[test]
    fn a_class_with_a_lone_surrogate_compiles() {
        // html5lib's `invalid_unicode_re`: a class of the invalid
        // codepoints, with the surrogates it can hold added through
        // `eval`. They are no character Rust can hold, so they are left
        // out of what is matched.
        let pattern = concat!(
            "[\u{1}-\u{8}\u{b}\u{e}-\u{1f}\u{7f}-\u{9f}",
            "\u{fdd0}-\u{fdef}\u{fffe}\u{ffff}",
            r"\uD800-\uDFFF]"
        );
        let regex = PyRegex::compile(pattern, 0, false).expect("compiles");
        assert_eq!(regex.spans_at("a", 0).expect("runs"), None);
        assert_eq!(
            regex.spans_at("\u{1}", 0).expect("runs"),
            Some(vec![Some((0, 1))])
        );
    }

    #[test]
    fn a_pattern_that_only_matches_a_surrogate_never_matches() {
        let regex = PyRegex::compile(r"\uD800", 0, false).expect("compiles");
        assert_eq!(regex.spans_at("a", 0).expect("runs"), None);
        let class = PyRegex::compile(r"[^\uD800]", 0, false).expect("compiles");
        assert_eq!(
            class.spans_at("a", 0).expect("runs"),
            Some(vec![Some((0, 1))])
        );
    }

    #[test]
    fn a_range_partly_of_surrogates_keeps_the_rest() {
        let above = PyRegex::compile(r"[\uD800-\uFFFF]", 0, false).expect("compiles");
        assert!(above.spans_at("\u{e000}", 0).expect("runs").is_some());
        assert_eq!(above.spans_at("-", 0).expect("runs"), None);
        let below = PyRegex::compile(r"[\u0000-\uDFFF]", 0, false).expect("compiles");
        assert!(below.spans_at("A", 0).expect("runs").is_some());
        assert_eq!(below.spans_at("\u{e000}", 0).expect("runs"), None);
        let ending = PyRegex::compile(r"[\uD7FF-\uD800]", 0, false).expect("compiles");
        assert!(ending.spans_at("\u{d7ff}", 0).expect("runs").is_some());
        assert_eq!(ending.spans_at("-", 0).expect("runs"), None);
        let literal = PyRegex::compile("[a-\\uDFFF]", 0, false).expect("compiles");
        assert!(literal.spans_at("b", 0).expect("runs").is_some());
        let negated = PyRegex::compile(r"[^\uD800-\uFFFF]", 0, false).expect("compiles");
        assert!(negated.spans_at("A", 0).expect("runs").is_some());
        assert_eq!(negated.spans_at("\u{e000}", 0).expect("runs"), None);
        let after = PyRegex::compile(r"[0-9-\uDFFF]", 0, false).expect("compiles");
        assert!(after.spans_at("-", 0).expect("runs").is_some());
        assert!(after.spans_at("5", 0).expect("runs").is_some());
        assert_eq!(after.spans_at("A", 0).expect("runs"), None);
        let wide = PyRegex::compile(r"[\U0000D800-\U0001F600]", 0, false).expect("compiles");
        assert!(wide.spans_at("\u{1f600}", 0).expect("runs").is_some());
    }

    #[test]
    fn a_reversed_range_of_surrogates_is_an_error() {
        assert!(PyRegex::compile(r"[\uDFFF-\uD800]", 0, false).is_err());
        assert!(PyRegex::compile(r"[\U0000DFFF-\U0000D800]", 0, false).is_err());
        assert!(PyRegex::compile(r"[\uFFFF-\uD800]", 0, false).is_err());
        assert!(PyRegex::compile(r"[\uD800-\uDFFF]", 0, false).is_ok());
    }

    #[test]
    fn a_caret_after_a_dropped_surrogate_is_itself() {
        let regex = PyRegex::compile(r"[\uD800^a]", 0, false).expect("compiles");
        assert!(regex.spans_at("a", 0).expect("runs").is_some());
        assert!(regex.spans_at("^", 0).expect("runs").is_some());
        assert_eq!(regex.spans_at("b", 0).expect("runs"), None);
    }

    #[test]
    fn octal_escapes_are_the_characters_they_number() {
        assert_eq!(first(r"a[\040\n]+b", 0, "xa \n b"), Some((1, 6)));
        assert_eq!(first(r"[\0-\40]x", 0, "a x"), Some((1, 3)));
        assert_eq!(first(r"\101\0", 0, "A\0"), Some((0, 2)));
        assert_eq!(first(r"\08", 0, "\x008"), Some((0, 2)));
        // Two digits outside a class name a group.
        assert_eq!(first(r"(a)\1", 0, "aa"), Some((0, 2)));
        assert!(PyRegex::compile(r"\400", 0, false).is_err());
        assert!(PyRegex::compile(r"[\400]", 0, false).is_err());
    }

    #[test]
    fn python_anchors_and_braces() {
        assert_eq!(first(r"a$", 0, "a\n"), Some((0, 1)));
        assert_eq!(first(r"a\Z", 0, "a\n"), None);
        assert_eq!(first(r"{a}", 0, "x{a}"), Some((1, 4)));
        assert_eq!(first(r"a{2}", 0, "aaa"), Some((0, 2)));
        assert_eq!(first(r"[[]", 0, "x["), Some((1, 2)));
        assert_eq!(first(r"[]a]", 0, "]"), Some((0, 1)));
    }
}
