//! Python regular expressions on fancy-regex: Python's syntax rewritten
//! where the engine's differs, so that lookarounds and backreferences
//! work as Python's do.

use fancy_regex::{Regex, RegexBuilder};

/// Each group's span in bytes, or `None` when it took no part.
pub(crate) type Spans = Vec<Option<(usize, usize)>>;

/// A compiled Python pattern.
pub(crate) struct PyRegex {
    regex: Regex,
    names: Vec<Option<String>>,
}

pub(crate) const IGNORECASE: i128 = 2;
pub(crate) const MULTILINE: i128 = 8;
pub(crate) const DOTALL: i128 = 16;
pub(crate) const VERBOSE: i128 = 64;
pub(crate) const ASCII: i128 = 256;

impl PyRegex {
    /// `source` with Python's `flags`; when `whole`, matching only the
    /// whole of what it is given (for `fullmatch`).
    pub(crate) fn compile(source: &str, flags: i128, whole: bool) -> Result<PyRegex, String> {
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
        let translated = translate(body, flags)?;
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
        let regex = RegexBuilder::new(&pattern)
            // No limit on how far the engine backtracks: a pattern runs
            // as long as Python's would.
            .backtrack_limit(usize::MAX)
            .build()
            .map_err(|e| format!("cannot compile pattern {source:?}: {e}"))?;
        let names = regex.capture_names().map(|n| n.map(String::from)).collect();
        Ok(PyRegex { regex, names })
    }

    /// The first match in `haystack` starting at or after byte `pos`.
    pub(crate) fn spans_at(&self, haystack: &str, pos: usize) -> Result<Option<Spans>, String> {
        let found = self
            .regex
            .captures_from_pos(haystack, pos)
            .map_err(|e| e.to_string())?;
        Ok(found.map(|caps| {
            (0..caps.len())
                .map(|n| caps.get(n).map(|m| (m.start(), m.end())))
                .collect()
        }))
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

/// Python's syntax as fancy-regex reads it: verbose whitespace and
/// comments taken out, characters a Rust class treats as operators
/// escaped, braces that are not repetitions escaped, `\Z` as `\z`, `$`
/// as Python's (before one final newline too), and `(?P=name)` as `\k`.
fn translate(source: &str, flags: i128) -> Result<String, String> {
    let verbose = flags & VERBOSE != 0;
    let ascii = flags & ASCII != 0;
    let multiline = flags & MULTILINE != 0;
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len() + 8);
    let mut at = 0;
    let mut class = false;
    // Whether the class just opened, where `]` is itself.
    let mut class_start = false;
    while at < chars.len() {
        let c = chars[at];
        if c == '\\' {
            let Some(&next) = chars.get(at + 1) else {
                return Err(format!("bad escape (end of pattern) in {source:?}"));
            };
            match next {
                'Z' if !class => out.push_str("\\z"),
                // Under ASCII, the classes are ASCII's alone.
                'w' | 'd' | 's' if ascii => {
                    let set = ascii_set(next);
                    if class {
                        out.push_str(set);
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
                    out.push('\\');
                    out.push(next);
                }
            }
            at += 2;
            class_start = false;
            continue;
        }
        if class {
            match c {
                ']' if !class_start => {
                    out.push(']');
                    class = false;
                }
                ']' => out.push_str("\\]"),
                '[' | '&' | '~' => {
                    out.push('\\');
                    out.push(c);
                }
                '-' if chars.get(at + 1) == Some(&'-') => out.push_str("\\-"),
                ' ' => out.push_str("\\x20"),
                '#' => out.push_str("\\#"),
                _ => out.push(c),
            }
            class_start = false;
            at += 1;
            continue;
        }
        match c {
            c if verbose && c.is_whitespace() => {}
            '#' if verbose => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
            }
            '[' => {
                out.push('[');
                class = true;
                class_start = true;
                if chars.get(at + 1) == Some(&'^') {
                    out.push('^');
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
                        return Err(format!("missing ) in {source:?}"));
                    };
                    out.push_str(&format!("\\k<{}>", &name[..end]));
                    at += 2 + 2 + end;
                } else if rest.starts_with('#') {
                    while at < chars.len() && chars[at] != ')' {
                        at += 1;
                    }
                } else {
                    out.push_str("(?");
                    at += 1;
                }
            }
            _ => out.push(c),
        }
        at += 1;
    }
    Ok(out)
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
    fn python_anchors_and_braces() {
        assert_eq!(first(r"a$", 0, "a\n"), Some((0, 1)));
        assert_eq!(first(r"a\Z", 0, "a\n"), None);
        assert_eq!(first(r"{a}", 0, "x{a}"), Some((1, 4)));
        assert_eq!(first(r"a{2}", 0, "aaa"), Some((0, 2)));
        assert_eq!(first(r"[[]", 0, "x["), Some((1, 2)));
        assert_eq!(first(r"[]a]", 0, "]"), Some((0, 1)));
    }
}
