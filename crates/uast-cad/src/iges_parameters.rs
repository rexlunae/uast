//! Reads the free-format parameters of an IGES global section.

/// The global section's parameters, in order and numbered from 1 at index
/// 0, with the delimiters they were read with. A Hollerith string `5HHello`
/// is its text; any other parameter is its text trimmed, and an empty one
/// is `None`. `None` overall when a Hollerith string runs past the end.
pub(crate) fn global_parameters(text: &[u8]) -> Option<(u8, u8, Vec<Option<String>>)> {
    let mut at = 0;
    let delimiter = |at: &mut usize, default: u8| -> Option<u8> {
        while text.get(*at) == Some(&b' ') {
            *at += 1;
        }
        if text[*at..].starts_with(b"1H") {
            let delimiter = *text.get(*at + 2)?;
            *at += 3;
            Some(delimiter)
        } else {
            Some(default)
        }
    };
    let parameter = delimiter(&mut at, b',')?;
    let mut parameters = vec![Some(char::from(parameter).to_string())];
    // The second parameter can only be read once the first has said what
    // separates them.
    let mut record = b';';
    if text.get(at) == Some(&parameter) {
        at += 1;
        record = delimiter(&mut at, b';')?;
        parameters.push(Some(char::from(record).to_string()));
    } else {
        return Some((parameter, record, parameters));
    }
    loop {
        match text.get(at) {
            Some(&b) if b == parameter => at += 1,
            _ => return Some((parameter, record, parameters)),
        }
        let start = at;
        while text.get(at) == Some(&b' ') {
            at += 1;
        }
        let digits = text[at..].iter().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 && text.get(at + digits) == Some(&b'H') {
            let count: usize = std::str::from_utf8(&text[at..at + digits])
                .ok()?
                .parse()
                .ok()?;
            let from = at + digits + 1;
            let to = from.checked_add(count)?;
            let value = text.get(from..to)?;
            parameters.push(Some(String::from_utf8_lossy(value).into_owned()));
            at = to;
            while text.get(at) == Some(&b' ') {
                at += 1;
            }
        } else {
            at = start;
            while text.get(at).is_some_and(|&b| b != parameter && b != record) {
                at += 1;
            }
            let value = String::from_utf8_lossy(&text[start..at]).trim().to_string();
            parameters.push(Some(value).filter(|v| !v.is_empty()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::global_parameters;

    #[test]
    fn delimiters_and_holleriths_are_read() {
        let (parameter, record, values) =
            global_parameters(b"1H,,1H;,7HSURF114,,32,1.,4HINCH;   ").unwrap();
        assert_eq!((parameter, record), (b',', b';'));
        assert_eq!(values[2].as_deref(), Some("SURF114"));
        assert_eq!(values[3], None);
        assert_eq!(values[4].as_deref(), Some("32"));
        assert_eq!(values[6].as_deref(), Some("INCH"));
        assert_eq!(values.len(), 7);

        let (parameter, record, values) = global_parameters(b",,3HA;B,2;").unwrap();
        assert_eq!((parameter, record), (b',', b';'));
        assert_eq!(values[2].as_deref(), Some("A;B"));
        assert_eq!(values[3].as_deref(), Some("2"));

        let (parameter, _, values) = global_parameters(b"1H//1H;/3HA,B/4;").unwrap();
        assert_eq!(parameter, b'/');
        assert_eq!(values[2].as_deref(), Some("A,B"));
        assert_eq!(global_parameters(b",,9HSHORT;"), None);
    }
}
