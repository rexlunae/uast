//! `cfg` predicates: `unix`, `feature = "std"`, `all(...)`, `any(...)`,
//! `not(...)`.

/// Whether `predicate` holds for the settings `cfg`.
pub(crate) fn holds(predicate: &str, cfg: &[(String, Option<String>)]) -> bool {
    let p = predicate.trim();
    for (word, all) in [("all", true), ("any", false)] {
        if let Some(rest) = p.strip_prefix(word)
            && let Some(inner) = rest
                .trim_start()
                .strip_prefix('(')
                .and_then(|r| r.strip_suffix(')'))
        {
            let parts = split(inner);
            return if all {
                parts.iter().all(|x| holds(x, cfg))
            } else {
                parts.iter().any(|x| holds(x, cfg))
            };
        }
    }
    if let Some(rest) = p.strip_prefix("not")
        && let Some(inner) = rest
            .trim_start()
            .strip_prefix('(')
            .and_then(|r| r.strip_suffix(')'))
    {
        return !holds(inner, cfg);
    }
    match p.split_once('=') {
        Some((key, value)) => {
            let key = key.trim();
            let value = value.trim().trim_matches('"');
            cfg.iter()
                .any(|(k, v)| k == key && v.as_deref() == Some(value))
        }
        None => cfg.iter().any(|(k, v)| k == p && v.is_none()),
    }
}

/// `text` split at the commas outside parentheses and quotes.
fn split(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0;
    let mut quoted = false;
    let mut current = String::new();
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                if !current.trim().is_empty() {
                    out.push(current.trim().to_string());
                }
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::holds;

    #[test]
    fn predicates_combine() {
        let cfg = vec![
            ("unix".to_string(), None),
            ("feature".to_string(), Some("std".to_string())),
        ];
        assert!(holds("unix", &cfg));
        assert!(holds("feature = \"std\"", &cfg));
        assert!(!holds("feature = \"alloc\"", &cfg));
        assert!(holds("all(unix, not(windows))", &cfg));
        assert!(holds("any(windows, feature = \"std\")", &cfg));
    }
}
