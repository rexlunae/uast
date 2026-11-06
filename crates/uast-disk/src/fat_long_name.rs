//! The pieces of a FAT long file name, gathered before the short entry they name.

/// The pieces of a long name read so far, which precede the short entry they name.
#[derive(Default)]
pub(crate) struct FatLongName {
    /// The name's UTF-16 units, by piece, in the order the pieces are numbered.
    pieces: Vec<Vec<u16>>,
    /// The piece number expected next, counting down to one.
    expected: u8,
    checksum: u8,
    broken: bool,
    present: bool,
}

impl FatLongName {
    pub(crate) fn add(&mut self, raw: &[u8]) {
        let order = raw[0];
        let number = order & 0x1F;
        if order & 0x40 != 0 {
            *self = Self {
                pieces: vec![Vec::new(); usize::from(number)],
                expected: number,
                checksum: raw[13],
                broken: number == 0,
                present: true,
            };
        } else if !self.present {
            self.present = true;
            self.broken = true;
        }
        if self.broken || number != self.expected || raw[13] != self.checksum || number == 0 {
            self.broken = true;
            return;
        }
        let units = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
            .iter()
            .map(|at| u16::from_le_bytes([raw[*at], raw[*at + 1]]));
        self.pieces[usize::from(number - 1)] = units.collect();
        self.expected = number - 1;
    }

    /// The assembled name and whether it belongs to a short name with `checksum`.
    pub(crate) fn finish(self, checksum: u8) -> (Option<String>, Option<bool>) {
        if !self.present {
            return (None, None);
        }
        let complete = !self.broken && self.expected == 0;
        let units: Vec<u16> = self
            .pieces
            .concat()
            .into_iter()
            .take_while(|unit| *unit != 0)
            .collect();
        let name = (!units.is_empty()).then(|| String::from_utf16_lossy(&units));
        (name, Some(complete && self.checksum == checksum))
    }
}

/// The checksum of an 8.3 name that each piece of its long name carries.
pub(crate) fn checksum(name: &[u8]) -> u8 {
    name.iter()
        .fold(0u8, |sum, byte| sum.rotate_right(1).wrapping_add(*byte))
}
