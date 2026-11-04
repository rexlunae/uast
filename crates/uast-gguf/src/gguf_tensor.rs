use serde::{Deserialize, Serialize};

/// One tensor descriptor in a GGUF container.
///
/// The descriptor names the tensor, its shape and the numeric type the file
/// stores it in, and gives the offset of its data from the start of the data
/// section. The data itself is not read: a checkpoint is gigabytes, and the
/// descriptor is what a reader of the tree is looking for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufTensor {
    pub name: String,
    pub shape: Vec<u64>,
    /// The numeric type code the container declares for this tensor.
    pub value_type: u32,
    /// The offset of the tensor's data from the start of the data section.
    pub offset: u64,
}

impl GgufTensor {
    /// The number of values the tensor holds, from its shape.
    pub fn len(&self) -> u64 {
        self.shape.iter().product()
    }

    /// Whether the tensor holds no values, which a declared tensor never does.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
