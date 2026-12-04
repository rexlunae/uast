use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// Node kinds of the CFB dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CfbNode {
    File,
    Header,
    AllocationTable,
    Storage,
    Stream,
}

impl CfbNode {
    pub const fn name(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Header => "Header",
            Self::AllocationTable => "AllocationTable",
            Self::Storage => "Storage",
            Self::Stream => "Stream",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "File" => Self::File,
            "Header" => Self::Header,
            "AllocationTable" => Self::AllocationTable,
            "Storage" => Self::Storage,
            "Stream" => Self::Stream,
            _ => return None,
        })
    }

    pub const fn node_type(self) -> NodeType {
        NodeType::dialect(
            DialectId::CFB,
            match self {
                Self::File => 1,
                Self::Header => 2,
                Self::AllocationTable => 3,
                Self::Storage => 4,
                Self::Stream => 5,
            },
        )
    }

    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::CFB {
            return None;
        }
        Some(match node_type.type_id {
            1 => Self::File,
            2 => Self::Header,
            3 => Self::AllocationTable,
            4 => Self::Storage,
            5 => Self::Stream,
            _ => return None,
        })
    }
}
