//! Python string literal text.

/// The prefix letters of a string start (`rb"` gives `rb`), lowercased.
pub(crate) fn prefix(start: &str) -> String {
    start
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// `text` with Python's backslash escapes decoded, or what is wrong with
/// an escape that names a character Unicode does not have.
pub(crate) fn unescape(text: &str) -> Result<String, String> {
    unescape_in(text, false)
}

/// `text` of a bytes literal with its escapes decoded: those of strings but
/// `\u`, `\U` and `\N`, which bytes keep as they are.
pub(crate) fn unescape_bytes(text: &str) -> Result<String, String> {
    unescape_in(text, true)
}

fn unescape_in(text: &str, bytes: bool) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(e) = chars.next() else {
            out.push('\\');
            break;
        };
        match e {
            '\n' => {}
            '\\' => out.push('\\'),
            '\'' => out.push('\''),
            '"' => out.push('"'),
            'a' => out.push('\x07'),
            'b' => out.push('\x08'),
            'f' => out.push('\x0c'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'v' => out.push('\x0b'),
            '0'..='7' => {
                let mut value = e.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    match chars.peek().and_then(|c| c.to_digit(8)) {
                        Some(d) => {
                            value = value * 8 + d;
                            chars.next();
                        }
                        None => break,
                    }
                }
                out.extend(char::from_u32(value));
            }
            'u' | 'U' | 'N' if bytes => {
                out.push('\\');
                out.push(e);
            }
            // `\N{NAME}`: the character Unicode gives that name.
            'N' => {
                let named = chars.next_if_eq(&'{').is_some();
                let name: String = chars.by_ref().take_while(|&c| c != '}').collect();
                match unicode_names2::character(&name) {
                    Some(c) if named => out.push(c),
                    _ => return Err(format!("unknown Unicode character name: \\N{{{name}}}")),
                }
            }
            'x' | 'u' | 'U' => {
                let width = match e {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let digits: String = (0..width).filter_map(|_| chars.next()).collect();
                match u32::from_str_radix(&digits, 16)
                    .ok()
                    .and_then(char::from_u32)
                {
                    Some(c) => out.push(c),
                    None => {
                        out.push('\\');
                        out.push(e);
                        out.push_str(&digits);
                    }
                }
            }
            other => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    Ok(out)
}

/// An f-string's literal text: `{{` and `}}` are single braces.
pub(crate) fn unbrace(text: &str) -> String {
    text.replace("{{", "{").replace("}}", "}")
}
