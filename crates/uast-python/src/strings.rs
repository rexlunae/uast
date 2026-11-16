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
                let digits: String = (0..width)
                    .map_while(|_| chars.next_if(char::is_ascii_hexdigit))
                    .collect();
                let escape = match e {
                    'x' => "\\xXX",
                    'u' => "\\uXXXX",
                    _ => "\\UXXXXXXXX",
                };
                if digits.len() < width {
                    return Err(format!(
                        "(unicode error) 'unicodeescape' codec can't decode bytes: \
                         truncated {escape} escape"
                    ));
                }
                match u32::from_str_radix(&digits, 16).map(char::from_u32) {
                    Ok(Some(c)) => out.push(c),
                    // A surrogate alone is no character, and this
                    // interpreter's text is characters only (CPython's
                    // holds it). Saying so beats keeping the escape as
                    // written, which is other text.
                    Ok(None) if digits.len() <= 8 && is_surrogate(&digits) => {
                        return Err(format!(
                            "(unicode error) text here cannot hold the lone surrogate \
                             \\{e}{digits}"
                        ));
                    }
                    _ => {
                        return Err("(unicode error) 'unicodeescape' codec can't decode bytes: \
                             illegal Unicode character"
                            .to_string());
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

/// Whether the hexadecimal `digits` name a surrogate (U+D800 to U+DFFF).
fn is_surrogate(digits: &str) -> bool {
    u32::from_str_radix(digits, 16).is_ok_and(|value| (0xD800..=0xDFFF).contains(&value))
}

/// An f-string's literal text: `{{` and `}}` are single braces.
pub(crate) fn unbrace(text: &str) -> String {
    text.replace("{{", "{").replace("}}", "}")
}
