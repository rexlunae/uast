//! The storage block a quantized tensor type is built from.

use serde::{Deserialize, Serialize};

/// How many values one storage block of a tensor type holds, and how many bytes
/// that block occupies.
///
/// Quantized types are not arrays of numbers: `Q4_K` stores 256 values in 144
/// bytes, and `MXFP4` stores 32 values in 17 bytes. A tensor's descriptor gives
/// its shape, and only the block layout turns that shape into a byte extent, so
/// the layout is part of what the container says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GgufBlock {
    /// The number of values one block holds.
    pub values: u64,
    /// The number of bytes one block occupies.
    pub bytes: u64,
}

impl GgufBlock {
    /// A block of `values` values in `bytes` bytes.
    pub const fn new(values: u64, bytes: u64) -> Self {
        Self { values, bytes }
    }

    /// How many sixteenth-bits one value costs in this layout.
    ///
    /// Scaled to sixteenths so the answer stays an integer and exact: the rates
    /// are not all quarters. `MXFP4` is 32 values in 17 bytes — 4.25 bits, 68
    /// sixteenths; `Q4_K` is 256 values in 144 bytes — 4.5 bits, 72 sixteenths;
    /// `Q2_K` is 256 values in 84 bytes — 2.625 bits, 42 sixteenths, which
    /// quarters would truncate to 2.5.
    pub const fn bits_per_value_sixteenths(self) -> u64 {
        self.bytes * 8 * 16 / self.values
    }

    /// The byte extent of `values` values in this layout, when they fill whole
    /// blocks.
    pub const fn bytes_for(self, values: u64) -> Option<u64> {
        if !values.is_multiple_of(self.values) {
            return None;
        }
        (values / self.values).checked_mul(self.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::GgufBlock;

    #[test]
    fn a_four_bit_block_costs_four_bits_a_value() {
        // MXFP4: 32 values in 17 bytes, which is the 4.25 bits the checkpoint
        // README quotes.
        let block = GgufBlock::new(32, 17);
        assert_eq!(block.bits_per_value_sixteenths(), 68);
        assert_eq!(block.bytes_for(32), Some(17));
        assert_eq!(block.bytes_for(320), Some(170));
    }

    #[test]
    fn a_rate_that_is_not_a_quarter_stays_exact() {
        // Q2_K is 2.625 bits a value, which a scale of quarters would round down.
        assert_eq!(GgufBlock::new(256, 84).bits_per_value_sixteenths(), 42);
        // Q3_K and Q6_K are eighths; Q4_K and Q8_0 are halves and whole bits.
        assert_eq!(GgufBlock::new(256, 110).bits_per_value_sixteenths(), 55);
        assert_eq!(GgufBlock::new(256, 210).bits_per_value_sixteenths(), 105);
        assert_eq!(GgufBlock::new(256, 144).bits_per_value_sixteenths(), 72);
        assert_eq!(GgufBlock::new(32, 34).bits_per_value_sixteenths(), 136);
    }

    #[test]
    fn a_shape_that_does_not_fill_blocks_has_no_extent() {
        assert_eq!(GgufBlock::new(256, 144).bytes_for(255), None);
        assert_eq!(GgufBlock::new(256, 144).bytes_for(512), Some(288));
    }
}
