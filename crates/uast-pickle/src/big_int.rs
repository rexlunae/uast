//! Integers past 64 bits, between the little-endian two's complement bytes
//! a pickle writes them in and the decimal digits a tree holds them as.

/// The decimal digits, with a `-` when negative, of the little-endian two's
/// complement integer `bytes`.
pub(crate) fn decimal_of_le(bytes: &[u8]) -> String {
    let negative = bytes.last().is_some_and(|&b| b & 0x80 != 0);
    // The magnitude, little-endian: the bytes negated when the value is.
    let mut magnitude: Vec<u8> = bytes.to_vec();
    if negative {
        let mut carry = true;
        for b in magnitude.iter_mut() {
            *b = !*b;
            if carry {
                let (sum, over) = b.overflowing_add(1);
                *b = sum;
                carry = over;
            }
        }
    }
    // Base 2^32 limbs, most significant first, divided by 10^9 until zero.
    let mut limbs: Vec<u32> = magnitude
        .chunks(4)
        .rev()
        .map(|chunk| {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            u32::from_le_bytes(word)
        })
        .collect();
    let mut groups = Vec::new();
    while limbs.iter().any(|&l| l != 0) {
        let mut remainder = 0u64;
        for limb in limbs.iter_mut() {
            let value = (remainder << 32) | u64::from(*limb);
            *limb = (value / 1_000_000_000) as u32;
            remainder = value % 1_000_000_000;
        }
        groups.push(remainder as u32);
        while limbs.first() == Some(&0) {
            limbs.remove(0);
        }
    }
    let mut digits = String::new();
    if negative {
        digits.push('-');
    }
    match groups.split_last() {
        None => digits.push('0'),
        Some((first, rest)) => {
            digits.push_str(&first.to_string());
            for group in rest.iter().rev() {
                digits.push_str(&format!("{group:09}"));
            }
        }
    }
    digits
}

/// The shortest little-endian two's complement bytes of the integer whose
/// decimal digits are `digits` (an optional sign, then `0`-`9`), as
/// CPython's `encode_long` gives them: none for zero.
pub(crate) fn le_of_decimal(digits: &str) -> Option<Vec<u8>> {
    let (negative, digits) = match digits.as_bytes().first() {
        Some(b'-') => (true, &digits[1..]),
        Some(b'+') => (false, &digits[1..]),
        _ => (false, digits),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // The magnitude in little-endian bytes, by multiply and add.
    let mut magnitude: Vec<u8> = Vec::new();
    for d in digits.bytes() {
        let mut carry = u32::from(d - b'0');
        for b in magnitude.iter_mut() {
            let value = u32::from(*b) * 10 + carry;
            *b = value as u8;
            carry = value >> 8;
        }
        while carry != 0 {
            magnitude.push(carry as u8);
            carry >>= 8;
        }
    }
    while magnitude.last() == Some(&0) {
        magnitude.pop();
    }
    if magnitude.is_empty() {
        return Some(Vec::new());
    }
    // Room for the sign bit, then the negation.
    magnitude.push(0);
    if negative {
        let mut carry = true;
        for b in magnitude.iter_mut() {
            *b = !*b;
            if carry {
                let (sum, over) = b.overflowing_add(1);
                *b = sum;
                carry = over;
            }
        }
    }
    // The shortest form: a top byte that only repeats the sign goes.
    while magnitude.len() > 1 {
        let top = magnitude[magnitude.len() - 1];
        let next = magnitude[magnitude.len() - 2];
        if (top == 0 && next & 0x80 == 0) || (top == 0xff && next & 0x80 != 0) {
            magnitude.pop();
        } else {
            break;
        }
    }
    Some(magnitude)
}

/// `value` as CPython's `encode_long` writes it.
pub(crate) fn le_of_i64(value: i64) -> Vec<u8> {
    if value == 0 {
        return Vec::new();
    }
    let mut bytes = value.to_le_bytes().to_vec();
    while bytes.len() > 1 {
        let top = bytes[bytes.len() - 1];
        let next = bytes[bytes.len() - 2];
        if (top == 0 && next & 0x80 == 0) || (top == 0xff && next & 0x80 != 0) {
            bytes.pop();
        } else {
            break;
        }
    }
    bytes
}

/// The little-endian two's complement integer `bytes`, when it fits 64 bits.
pub(crate) fn i64_of_le(bytes: &[u8]) -> Option<i64> {
    if bytes.len() > 8 {
        return None;
    }
    if bytes.is_empty() {
        return Some(0);
    }
    let fill = if bytes[bytes.len() - 1] & 0x80 != 0 {
        0xff
    } else {
        0
    };
    let mut word = [fill; 8];
    word[..bytes.len()].copy_from_slice(bytes);
    Some(i64::from_le_bytes(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_values_encode_as_cpython_does() {
        assert_eq!(le_of_i64(0), Vec::<u8>::new());
        assert_eq!(le_of_i64(255), vec![0xff, 0x00]);
        assert_eq!(le_of_i64(-128), vec![0x80]);
        assert_eq!(le_of_i64(-129), vec![0x7f, 0xff]);
        assert_eq!(le_of_i64(1 << 40), vec![0, 0, 0, 0, 0, 1]);
        for n in [
            0i64,
            1,
            -1,
            127,
            128,
            -128,
            -129,
            1 << 40,
            i64::MIN,
            i64::MAX,
        ] {
            assert_eq!(le_of_decimal(&n.to_string()), Some(le_of_i64(n)), "{n}");
            assert_eq!(i64_of_le(&le_of_i64(n)), Some(n));
            assert_eq!(decimal_of_le(&le_of_i64(n)), n.to_string());
        }
    }

    #[test]
    fn big_values_round_trip() {
        // 2**100 and -(2**100) + 1, as CPython encodes them.
        let big = "1267650600228229401496703205376";
        let bytes = le_of_decimal(big).unwrap();
        assert_eq!(bytes.len(), 13);
        assert_eq!(bytes[12], 0x10);
        assert_eq!(decimal_of_le(&bytes), big);
        let negative = "-1267650600228229401496703205375";
        assert_eq!(decimal_of_le(&le_of_decimal(negative).unwrap()), negative);
        assert_eq!(le_of_decimal("-0"), Some(vec![]));
        assert_eq!(le_of_decimal("12a"), None);
    }
}
