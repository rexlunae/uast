//! What a narrow string literal's text holds: its bytes, escapes decoded,
//! as the lowering stores them and `sizeof` counts them.

/// The bytes a string literal's text gives, without the terminating NUL:
/// its source characters' UTF-8, and each escape's byte, or a universal
/// character name's UTF-8.
pub(crate) fn string_bytes(text: &str) -> Vec<u8> {
    let Some(open) = text.find('"') else {
        return vec![];
    };
    let close = text.rfind('"').unwrap_or(text.len());
    if close <= open {
        return vec![];
    }
    let body = &text[open + 1..close];
    if text[..open].ends_with('R') {
        let inner = body.find('(').map(|i| &body[i + 1..]).unwrap_or(body);
        let inner = inner.rfind(')').map(|i| &inner[..i]).unwrap_or(inner);
        return inner.as_bytes().to_vec();
    }
    let bytes = body.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        i += 1;
        if c != b'\\' || i >= bytes.len() {
            out.push(c);
            continue;
        }
        let e = bytes[i];
        i += 1;
        out.push(match e {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'a' => 7,
            b'b' => 8,
            b'f' => 12,
            b'v' => 11,
            // As many digits as are written; the byte is the value's
            // last, as g++ keeps it ("hex escape sequence out of range").
            b'x' => {
                let mut v: u8 = 0;
                while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                    let digit = (bytes[i] as char).to_digit(16).unwrap_or(0) as u8;
                    v = v.wrapping_mul(16).wrapping_add(digit);
                    i += 1;
                }
                v
            }
            b'0'..=b'7' => {
                let mut v: u32 = u32::from(e - b'0');
                let mut n = 1;
                while n < 3 && i < bytes.len() && (b'0'..=b'7').contains(&bytes[i]) {
                    v = v * 8 + u32::from(bytes[i] - b'0');
                    i += 1;
                    n += 1;
                }
                v as u8
            }
            // `é`, `\U0001f600`: the character's UTF-8.
            b'u' | b'U' => {
                let digits = if e == b'u' { 4 } else { 8 };
                let mut v: u32 = 0;
                let mut n = 0;
                while n < digits && i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                    v = v * 16 + (bytes[i] as char).to_digit(16).unwrap_or(0);
                    i += 1;
                    n += 1;
                }
                let mut buffer = [0u8; 4];
                match char::from_u32(v) {
                    Some(ch) => {
                        out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                        continue;
                    }
                    None => v as u8,
                }
            }
            other => other,
        });
    }
    out
}
