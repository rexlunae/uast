//! One accessor of a glTF asset, as read.

use serde::{Deserialize, Serialize};

use crate::{AccessorType, ComponentType};

/// One accessor of a glTF asset: where its elements are and what they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GltfAccessor {
    /// Byte offset of the accessor's object in the file.
    pub offset: u64,
    /// The buffer view it reads, if any; an accessor without one is zeros.
    pub buffer_view: Option<usize>,
    pub byte_offset: u64,
    /// `None` when the asset gives a code glTF does not define.
    pub component_type: Option<ComponentType>,
    /// `None` when the asset gives a name glTF does not define.
    pub accessor_type: Option<AccessorType>,
    pub count: u64,
    pub normalized: bool,
    /// Whether it has a `sparse` member.
    pub sparse: bool,
    /// Whether its last element ends inside its buffer view, or `None` when
    /// there is no buffer view, or no known element size, to check against.
    /// A sparse accessor's substitutions are not checked.
    pub bounds_ok: Option<bool>,
}
