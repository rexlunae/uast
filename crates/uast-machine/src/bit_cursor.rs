/// A position in an LLVM bitstream, read as LLVM writes it: fields packed from the
/// least significant bit of each little-endian 32-bit word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BitCursor<'a> {
    bytes: &'a [u8],
    /// The position, in bits from the start of `bytes`.
    at: usize,
    /// Where the stream ends, in bits.
    end: usize,
}

impl<'a> BitCursor<'a> {
    /// A cursor at the start of `bytes`, which ends with them.
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            end: bytes.len() * 8,
        }
    }

    /// The position, in bits.
    pub(crate) fn at(&self) -> usize {
        self.at
    }

    /// Where the stream ends, in bits.
    pub(crate) fn end(&self) -> usize {
        self.end
    }

    /// The bits left before the end.
    pub(crate) fn remaining(&self) -> usize {
        self.end - self.at
    }

    /// Moves to `at`, which must not be past the end.
    pub(crate) fn seek(&mut self, at: usize) -> Option<()> {
        (at <= self.end).then(|| self.at = at)
    }

    /// The next `width` bits (at most 64) as a number, low bits first.
    pub(crate) fn fixed(&mut self, width: u32) -> Option<u64> {
        let width = width as usize;
        if width > 64 || width > self.remaining() {
            return None;
        }
        let mut value = 0u64;
        let mut done = 0;
        while done < width {
            let bit = self.at + done;
            let byte = self.bytes[bit / 8];
            let shift = bit % 8;
            let take = (8 - shift).min(width - done);
            let chunk = (u64::from(byte) >> shift) & ((1u64 << take) - 1);
            value |= chunk << done;
            done += take;
        }
        self.at += width;
        Some(value)
    }

    /// A variable-width number in `width`-bit chunks, each but the last with its high
    /// bit set. A value wider than 64 bits is malformed.
    pub(crate) fn vbr(&mut self, width: u32) -> Option<u64> {
        if !(2..=32).contains(&width) {
            return None;
        }
        let high = 1u64 << (width - 1);
        let mut value = 0u64;
        let mut shift = 0u32;
        loop {
            let chunk = self.fixed(width)?;
            let bits = chunk & (high - 1);
            if bits != 0 && (shift >= 64 || bits.leading_zeros() < shift) {
                return None;
            }
            if shift < 64 {
                value |= bits << shift;
            }
            if chunk & high == 0 {
                return Some(value);
            }
            shift += width - 1;
        }
    }

    /// Skips to the next 32-bit boundary.
    pub(crate) fn align(&mut self) -> Option<()> {
        let aligned = self.at.div_ceil(32) * 32;
        self.seek(aligned)
    }
}

#[cfg(test)]
mod tests {
    use super::BitCursor;

    #[test]
    fn fields_are_read_low_bits_first() {
        // 0b1011_0110: 2 bits (0b10), then 3 (0b101), then 3 (0b101).
        let mut cursor = BitCursor::new(&[0b1011_0110, 0xff, 0x01]);
        assert_eq!(cursor.fixed(2), Some(0b10));
        assert_eq!(cursor.fixed(3), Some(0b101));
        assert_eq!(cursor.fixed(3), Some(0b101));
        // Across a byte boundary.
        assert_eq!(cursor.fixed(9), Some(0x1ff));
        assert_eq!(cursor.at(), 17);
        assert_eq!(cursor.fixed(8), None);
        assert_eq!(cursor.fixed(7), Some(0));
        assert_eq!(cursor.remaining(), 0);
    }

    #[test]
    fn variable_width_numbers_continue_while_their_high_bit_is_set() {
        // vbr4 of 27 (0b11011): 0b1011 (low 3 bits 011, continue), then 0b0011.
        let mut cursor = BitCursor::new(&[0b0011_1011]);
        assert_eq!(cursor.vbr(4), Some(27));
        assert_eq!(BitCursor::new(&[0]).vbr(1), None);
        // A value that never ends runs out of bits.
        assert_eq!(BitCursor::new(&[0xff, 0xff]).vbr(4), None);
        // A value wider than 64 bits is refused.
        let wide = [0xffu8; 12];
        let mut bytes = wide.to_vec();
        bytes.push(0x01);
        assert_eq!(BitCursor::new(&bytes).vbr(8), None);
    }

    #[test]
    fn alignment_moves_to_the_next_word() {
        let mut cursor = BitCursor::new(&[0; 8]);
        cursor.fixed(3).unwrap();
        cursor.align().unwrap();
        assert_eq!(cursor.at(), 32);
        cursor.align().unwrap();
        assert_eq!(cursor.at(), 32);
        cursor.fixed(1).unwrap();
        cursor.align().unwrap();
        assert_eq!(cursor.at(), 64);
        assert_eq!(cursor.end(), 64);
        let mut short = BitCursor::new(&[0; 2]);
        short.fixed(1).unwrap();
        assert_eq!(short.align(), None);
    }
}
