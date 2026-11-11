//! GN's wildcard patterns (GN reference, `filter_include`): `*` matches any
//! run of characters and `\b` a path boundary (the start or end of the
//! string, or a `/`).

/// Whether `text` matches `pattern`.
pub(crate) fn matches(pattern: &str, text: &str) -> bool {
    fn go(p: &[u8], t: &[u8], at: usize) -> bool {
        if p.is_empty() {
            return at == t.len();
        }
        if p[0] == b'*' {
            let rest = &p[1..];
            return (at..=t.len()).any(|i| go(rest, t, i));
        }
        if p.starts_with(b"\\b") {
            let boundary = at == 0 || at == t.len() || t[at - 1] == b'/' || t[at] == b'/';
            if !boundary {
                return false;
            }
            // A boundary at a `/` may consume it.
            if at < t.len() && t[at] == b'/' && go(&p[2..], t, at + 1) {
                return true;
            }
            return go(&p[2..], t, at);
        }
        at < t.len() && t[at] == p[0] && go(&p[1..], t, at + 1)
    }
    go(pattern.as_bytes(), text.as_bytes(), 0)
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn wildcards_and_boundaries() {
        assert!(matches("*.cc", "//a/b.cc"));
        assert!(!matches("*.cc", "//a/b.h"));
        assert!(matches("*\\bwin/*", "//a/win/x.cc"));
        assert!(!matches("*\\bwin/*", "//a/darwin/x.cc"));
        assert!(matches("*_win.cc", "foo_win.cc"));
        assert!(matches("*", ""));
    }
}
