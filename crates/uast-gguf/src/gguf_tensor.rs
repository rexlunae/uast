use serde::{Deserialize, Serialize};

use crate::GgufTensorType;

/// One tensor descriptor in a GGUF container.
///
/// The descriptor names the tensor, its shape, the numeric type the file stores
/// it in, and gives the offset of its data from the start of the data section.
/// The data itself is not read: a checkpoint is gigabytes, and the descriptor is
/// what a reader of the tree is looking for.
///
/// The shape counts *values*, not bytes. A `Q4_K` tensor of 4096 values is 2304
/// bytes on disk, and only the type's block layout turns one number into the
/// other, which is what [`GgufTensor::bytes`] does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufTensor {
    pub name: String,
    pub shape: Vec<u64>,
    /// The numeric type the container declares for this tensor.
    pub value_type: GgufTensorType,
    /// The offset of the tensor's data from the start of the data section.
    pub offset: u64,
}

impl GgufTensor {
    /// The number of values the tensor holds, from its shape.
    pub fn values(&self) -> u64 {
        self.shape.iter().product()
    }

    /// Whether the tensor holds no values, which a declared tensor never does.
    pub fn is_empty(&self) -> bool {
        self.values() == 0
    }

    /// The byte extent of the tensor's data, when its type's layout is known.
    ///
    /// Returns `None` for a type this repository has no block layout for, and
    /// for a shape that does not fill whole blocks.
    pub fn bytes(&self) -> Option<u64> {
        self.value_type.bytes_for(self.values())
    }
}

#[cfg(test)]
mod tests {
    use super::GgufTensor;
    use crate::GgufTensorType;

    #[test]
    fn a_shape_counts_values_and_the_type_says_what_they_cost() {
        let tensor = GgufTensor {
            name: "blk.0.attn_q.weight".to_string(),
            shape: vec![4096, 4096],
            value_type: GgufTensorType::Q4K,
            offset: 0,
        };

        assert_eq!(tensor.values(), 16_777_216);
        // 65,536 blocks of 256 values in 144 bytes.
        assert_eq!(tensor.bytes(), Some(65_536 * 144));
        assert!(!tensor.is_empty());
    }

    #[test]
    fn an_unknown_type_has_no_extent_but_still_has_a_shape() {
        let tensor = GgufTensor {
            name: "odd".to_string(),
            shape: vec![256],
            value_type: GgufTensorType::Other(77),
            offset: 0,
        };

        assert_eq!(tensor.values(), 256);
        assert_eq!(tensor.bytes(), None);
    }
}
