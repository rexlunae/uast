//! Static reading of the `moz.build` files a checkout holds, for an
//! inventory and a report: what they declare outright, never a build graph.

/// The modules the build provides to a `moz.build`, rather than the standard
/// library.
const BUILD_MODULES: [&str; 8] = [
    "mozbuild",
    "mozpack",
    "mozconfigure",
    "mozfile",
    "mozpath",
    "mozversioncontrol",
    "mozterm",
    "mozversion",
];

/// Whether `module` is one the build provides.
pub fn build_module(module: &str) -> bool {
    let first = module.split('.').next().unwrap_or(module);
    BUILD_MODULES.contains(&first)
}

/// `line` with every `#` comment taken off, outside strings.
pub fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (at, c) in line.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '"' {
            quoted = true;
        } else if c == '#' {
            return &line[..at];
        }
    }
    line
}

/// Whether `text` opens a bracket it does not close, outside strings and
/// comments: the line ends inside one, so the statement goes on.
pub fn open_ended(text: &str) -> bool {
    let mut depth: i32 = 0;
    let mut quoted = false;
    let mut escaped = false;
    for c in strip_comment(text).chars() {
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth -= 1,
            _ => {}
        }
    }
    if quoted && !text.ends_with('\\') {
        return true;
    }
    depth > 0
}

/// The double-quoted strings in `text`, in order.
pub fn strings(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = strip_comment(text);
    while let Some(start) = rest.find('"') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('"') else {
            break;
        };
        out.push(rest[..end].to_string());
        rest = &rest[end + 1..];
    }
    out
}

/// The `NAME` a line of a `moz.build` assigns, with the operator it uses.
pub fn assignment(line: &str) -> Option<(&str, &'static str, &str)> {
    let line = strip_comment(line).trim();
    let (name, operator, value) = match line.split_once("+=") {
        Some((name, value)) => (name, "+=", value),
        None => {
            let (name, value) = line.split_once('=')?;
            (name, "=", value)
        }
    };
    let (name, index) = match name.trim().split_once('[') {
        Some((name, index)) => (name.trim(), Some(index.trim())),
        None => (name.trim(), None),
    };
    let plain = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    if !plain {
        return None;
    }
    let _ = index;
    Some((name, operator, value))
}

/// Whether `value` is a list of string literals, commas, brackets and
/// comments alone: nothing a static read cannot settle.
pub fn literal_list(value: &str) -> bool {
    let mut rest = strip_comment(value).trim();
    if rest.starts_with('(') || rest.starts_with('[') {
        rest = rest
            .trim_start_matches(['(', '['])
            .trim_end_matches([')', ']']);
    }
    if rest.trim().is_empty() {
        return true;
    }
    while let Some(start) = rest.find('"') {
        if !rest[..start]
            .trim_matches([',', ' ', '\n', '\t', '\r'])
            .is_empty()
        {
            return false;
        }
        rest = &rest[start + 1..];
        let Some(end) = rest.find('"') else {
            return false;
        };
        rest = &rest[end + 1..];
    }
    rest.trim_matches([',', ' ', '\n', '\t', '\r']).is_empty()
}
