use crate::bit_cursor::BitCursor;

/// One operand of an LLVM bitstream abbreviation: how a record field is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AbbreviationOp {
    /// A value the abbreviation fixes, which takes no bits.
    Literal(u64),
    /// A field of this many bits.
    Fixed(u32),
    /// A variable-width field in chunks of this many bits.
    Vbr(u32),
    /// A count, then that many elements written as the operand holds.
    Array(Box<AbbreviationOp>),
    /// A six-bit character from `[a-zA-Z0-9._]`.
    Char6,
    /// A count, then that many bytes, word-aligned before and after.
    Blob,
}

impl AbbreviationOp {
    /// Reads the definition of an abbreviation (after its `DEFINE_ABBREV` id): its
    /// operands, an array's element folded into it.
    pub(crate) fn define(cursor: &mut BitCursor<'_>) -> Option<Vec<Self>> {
        let count = cursor.vbr(5)?;
        let mut ops = Vec::new();
        let mut read = 0;
        while read < count {
            let op = Self::one(cursor)?;
            read += 1;
            if op == Self::Array(Box::new(Self::Literal(0))) {
                // The element is the next operand, and the array ends the definition.
                if read >= count {
                    return None;
                }
                let element = Self::one(cursor)?;
                read += 1;
                if matches!(element, Self::Array(_) | Self::Blob) {
                    return None;
                }
                ops.push(Self::Array(Box::new(element)));
            } else {
                ops.push(op);
            }
        }
        Some(ops)
    }

    /// One operand definition. An array is returned with a placeholder element.
    fn one(cursor: &mut BitCursor<'_>) -> Option<Self> {
        if cursor.fixed(1)? == 1 {
            return Some(Self::Literal(cursor.vbr(8)?));
        }
        match cursor.fixed(3)? {
            1 => match cursor.vbr(5)? {
                // A field of no bits is the constant zero, as LLVM reads it.
                0 => Some(Self::Literal(0)),
                width @ 1..=64 => Some(Self::Fixed(width as u32)),
                _ => None,
            },
            2 => match cursor.vbr(5)? {
                0 => Some(Self::Literal(0)),
                width @ 2..=32 => Some(Self::Vbr(width as u32)),
                _ => None,
            },
            3 => Some(Self::Array(Box::new(Self::Literal(0)))),
            4 => Some(Self::Char6),
            5 => Some(Self::Blob),
            _ => None,
        }
    }

    /// Reads one scalar value as this operand writes it.
    pub(crate) fn scalar(&self, cursor: &mut BitCursor<'_>) -> Option<u64> {
        match *self {
            Self::Literal(value) => Some(value),
            Self::Fixed(width) => cursor.fixed(width),
            Self::Vbr(width) => cursor.vbr(width),
            Self::Char6 => {
                let code = cursor.fixed(6)? as u8;
                Some(u64::from(match code {
                    0..=25 => b'a' + code,
                    26..=51 => b'A' + code - 26,
                    52..=61 => b'0' + code - 52,
                    62 => b'.',
                    _ => b'_',
                }))
            }
            Self::Array(_) | Self::Blob => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AbbreviationOp;
    use crate::bit_cursor::BitCursor;

    #[test]
    fn six_bit_characters_are_letters_digits_dot_and_underscore() {
        // 0, 26, 52, 62, 63 packed six bits each.
        let codes = [0u64, 26, 52, 62, 63];
        let packed: u64 = codes
            .iter()
            .enumerate()
            .map(|(index, code)| code << (6 * index))
            .sum();
        let bytes = packed.to_le_bytes();
        let mut cursor = BitCursor::new(&bytes);
        let read: Vec<u8> = codes
            .iter()
            .map(|_| AbbreviationOp::Char6.scalar(&mut cursor).unwrap() as u8)
            .collect();
        assert_eq!(read, b"aA0._");
    }

    #[test]
    fn a_definition_folds_an_array_with_its_element() {
        // [count=3 vbr5] [literal 7: 1, vbr8 7] [array: 0, 3] [char6: 0, 4]
        let fields: [(u64, u32); 7] = [(3, 5), (1, 1), (7, 8), (0, 1), (3, 3), (0, 1), (4, 3)];
        let mut packed = 0u64;
        let mut at = 0;
        for (value, width) in fields {
            packed |= value << at;
            at += width;
        }
        let bytes = packed.to_le_bytes();
        let ops = AbbreviationOp::define(&mut BitCursor::new(&bytes)).unwrap();
        assert_eq!(
            ops,
            [
                AbbreviationOp::Literal(7),
                AbbreviationOp::Array(Box::new(AbbreviationOp::Char6))
            ]
        );
        // An array with no element after it is malformed: [count=1] [array: 0, 3].
        let lone = (1u64 | (3 << 6)).to_le_bytes();
        assert_eq!(AbbreviationOp::define(&mut BitCursor::new(&lone)), None);
    }
}
