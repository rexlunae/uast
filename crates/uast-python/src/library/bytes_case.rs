//! The case of bytes: ASCII's letters only, as `bytes` knows them.

/// `b.capitalize()`: the first byte in upper case, the rest in lower.
pub(crate) fn capitalize(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_ascii_lowercase();
    if let Some(first) = out.first_mut() {
        first.make_ascii_uppercase();
    }
    out
}

/// `b.title()`: a letter after what is no letter in upper case, a
/// letter after a letter in lower.
pub(crate) fn title(bytes: &[u8]) -> Vec<u8> {
    let mut after_letter = false;
    bytes
        .iter()
        .map(|byte| {
            let cased = match after_letter {
                true => byte.to_ascii_lowercase(),
                false => byte.to_ascii_uppercase(),
            };
            after_letter = byte.is_ascii_alphabetic();
            cased
        })
        .collect()
}

/// `b.swapcase()`: each letter in the other case.
pub(crate) fn swapcase(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .map(|byte| match byte.is_ascii_uppercase() {
            true => byte.to_ascii_lowercase(),
            false => byte.to_ascii_uppercase(),
        })
        .collect()
}

/// `b.islower()`: there is a letter, and none is in upper case.
pub(crate) fn is_lower(bytes: &[u8]) -> bool {
    bytes.iter().any(u8::is_ascii_lowercase) && !bytes.iter().any(u8::is_ascii_uppercase)
}

/// `b.isupper()`: there is a letter, and none is in lower case.
pub(crate) fn is_upper(bytes: &[u8]) -> bool {
    bytes.iter().any(u8::is_ascii_uppercase) && !bytes.iter().any(u8::is_ascii_lowercase)
}

/// `b.istitle()`: there is a letter, each letter after what is no
/// letter is in upper case, and each letter after a letter in lower.
pub(crate) fn is_title(bytes: &[u8]) -> bool {
    let mut after_letter = false;
    let mut letters = false;
    for byte in bytes {
        if byte.is_ascii_uppercase() == after_letter && byte.is_ascii_alphabetic() {
            return false;
        }
        after_letter = byte.is_ascii_alphabetic();
        letters |= after_letter;
    }
    letters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_change_case_and_other_bytes_stay() {
        assert_eq!(capitalize(b"hELLO wORLD"), b"Hello world");
        assert_eq!(capitalize(b"\xe9cole"), b"\xe9cole");
        assert_eq!(title(b"they're bill's"), b"They'Re Bill'S");
        assert_eq!(title(b"a1b2"), b"A1B2");
        assert_eq!(swapcase(b"Hello World \xc9"), b"hELLO wORLD \xc9");
        assert_eq!(capitalize(b""), b"");
    }

    #[test]
    fn a_case_is_said_only_of_bytes_with_a_letter() {
        assert!(is_lower(b"a1b2") && !is_lower(b"123") && !is_lower(b"aB"));
        assert!(is_upper(b"HELLO") && !is_upper(b"") && !is_upper(b"Hello"));
        assert!(is_title(b"Hello World") && is_title(b"A") && is_title(b"A1A"));
        assert!(!is_title(b"A1a") && !is_title(b"hello") && !is_title(b"123"));
        assert!(!is_title(b"HEllo"));
    }
}
