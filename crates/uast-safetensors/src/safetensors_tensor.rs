//! One tensor descriptor in a safetensors header.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::SafetensorsDtype;

/// One tensor descriptor in a safetensors header.
///
/// The descriptor names the tensor, its dtype and its shape, and gives the byte
/// range its data occupies. The range is stored *relative to the start of the
/// payload*; [`SafetensorsTensor::begin`] and [`SafetensorsTensor::end`] hold
/// the absolute offsets, so a reader can slice the file it holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SafetensorsTensor {
    pub name: String,
    pub dtype: SafetensorsDtype,
    pub shape: Vec<u64>,
    /// The first byte of the tensor's data, from the start of the file.
    pub begin: u64,
    /// The byte after the tensor's data, from the start of the file.
    pub end: u64,
}

impl SafetensorsTensor {
    /// A tensor whose bytes run from `begin` to `end` in the file.
    pub fn new(
        name: String,
        dtype: SafetensorsDtype,
        shape: Vec<u64>,
        begin: u64,
        end: u64,
    ) -> Self {
        Self {
            name,
            dtype,
            shape,
            begin,
            end,
        }
    }

    /// The number of bytes the tensor's data occupies, from its own range.
    pub fn bytes(&self) -> u64 {
        self.end.saturating_sub(self.begin)
    }

    /// The number of elements the header's shape counts.
    ///
    /// The shape counts elements, but a packed dtype stores more than one
    /// element per byte, so this is not derivable from [`Self::bytes`] for every
    /// dtype; [`Self::packed_values`] is the comparison that says so.
    pub fn shape_values(&self) -> u64 {
        self.shape.iter().product()
    }

    /// The bytes one value of this tensor's dtype occupies.
    ///
    /// `None` when the dtype is unknown, because then the byte count cannot be
    /// related to the element count at all. A packed 4-bit dtype is unknown to
    /// this repository on purpose: it stores two values in a byte, so the answer
    /// is not a whole number of bytes per value.
    pub fn bytes_per_value(&self) -> Option<u64> {
        self.dtype.bytes_per_value()
    }

    /// Whether the shape and the byte range agree on the dtype's element size.
    ///
    /// `None` when the dtype is unknown. The comparison is in sixteenth-bits, so
    /// it holds for a packed dtype too: a `F4_E2M1` tensor of 128 values is 64
    /// bytes, and eight values of `F64` are also 64 bytes.
    pub fn is_size_consistent(&self) -> Option<bool> {
        let bits = self.dtype.bits_per_value_sixteenths()?;
        let claimed = self.shape_values().checked_mul(bits)?;
        // A byte is eight bits, which is 128 sixteenth-bits.
        Some(self.bytes().checked_mul(128)? == claimed)
    }
}

impl fmt::Display for SafetensorsTensor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}, ", self.name, self.dtype)?;
        for (index, dimension) in self.shape.iter().enumerate() {
            if index > 0 {
                f.write_str("×")?;
            }
            write!(f, "{dimension}")?;
        }
        write!(f, ") bytes {}..{}", self.begin, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::SafetensorsTensor;
    use crate::SafetensorsDtype;

    #[test]
    fn a_tensor_knows_its_bytes_and_its_elements() {
        // A BF16 tensor of 2048×4096 values is 16 MiB.
        let tensor = SafetensorsTensor::new(
            "blk.0.attn.weight".to_string(),
            SafetensorsDtype::Bf16,
            vec![2048, 4096],
            0,
            2048 * 4096 * 2,
        );

        assert_eq!(tensor.bytes(), 2048 * 4096 * 2);
        assert_eq!(tensor.shape_values(), 2048 * 4096);
        assert_eq!(tensor.is_size_consistent(), Some(true));
        assert!(tensor.to_string().contains("2048×4096"));
    }

    #[test]
    fn a_packed_tensor_is_consistent_when_its_bits_add_up() {
        // 128 values at four bits each is 64 bytes.
        let packed = SafetensorsTensor::new(
            "packed".to_string(),
            SafetensorsDtype::F4E2M1,
            vec![128],
            0,
            64,
        );
        assert_eq!(packed.bytes_per_value(), None);
        assert_eq!(packed.is_size_consistent(), Some(true));

        // Claiming 64 values for the same 64 bytes does not add up.
        let wrong = SafetensorsTensor::new(
            "wrong".to_string(),
            SafetensorsDtype::F4E2M1,
            vec![64],
            0,
            64,
        );
        assert_eq!(wrong.is_size_consistent(), Some(false));
    }

    #[test]
    fn an_unknown_dtype_cannot_be_related_to_its_bytes() {
        let tensor = SafetensorsTensor::new(
            "odd".to_string(),
            SafetensorsDtype::from_name("F8_E9M9"),
            vec![64, 128],
            0,
            4096,
        );

        assert_eq!(tensor.bytes(), 4096);
        assert_eq!(tensor.bytes_per_value(), None);
        assert_eq!(tensor.is_size_consistent(), None);
    }
}
