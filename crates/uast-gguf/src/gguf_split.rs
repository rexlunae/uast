//! The parts of a checkpoint that are spread over more than one file.

use serde::{Deserialize, Serialize};

/// The place of one file in a split checkpoint.
///
/// A large container is written as a numbered sequence of files, and each file
/// declares its own number in the sequence and the length of the sequence. The
/// tensor table in one file holds that file's tensors, so without the number and
/// the count a reader cannot say whether it holds a whole checkpoint or a slice
/// of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GgufSplit {
    /// The position of this file in the sequence, from 0.
    pub number: u32,
    /// How many files the checkpoint is written as.
    pub count: u32,
    /// The number of tensors over the whole sequence, when the file declares it.
    pub tensors: Option<u32>,
}

impl GgufSplit {
    /// A split of `count` files, of which this is file `number`.
    pub const fn new(number: u32, count: u32, tensors: Option<u32>) -> Self {
        Self {
            number,
            count,
            tensors,
        }
    }

    /// Whether this file holds the whole checkpoint by itself.
    pub const fn is_whole(&self) -> bool {
        self.count == 1
    }
}

#[cfg(test)]
mod tests {
    use super::GgufSplit;

    #[test]
    fn a_single_file_is_whole() {
        assert!(GgufSplit::new(0, 1, None).is_whole());
        assert!(!GgufSplit::new(1, 2, Some(1131)).is_whole());
    }
}
