//! One entry of an extent tree.

use serde::{Deserialize, Serialize};

use crate::{Ext4Extent, Ext4ExtentIndex};

/// One entry of an extent tree, which is a leaf or the root of a subtree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ext4Mapping {
    Extent(Ext4Extent),
    Index(Ext4ExtentIndex),
}

impl Ext4Mapping {
    /// The leaves under this entry, in file order.
    pub fn leaves(&self) -> Vec<Ext4Extent> {
        match self {
            Self::Extent(extent) => vec![*extent],
            Self::Index(index) => index.children.iter().flat_map(Self::leaves).collect(),
        }
    }
}
