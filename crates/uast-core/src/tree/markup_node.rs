//! The node vocabulary of the chat-markup dialect (registry id 10).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of the chat-markup dialect.
///
/// Both checkpoints under `/tank/share/models` carry the same grammar in two
/// spellings: DeepSeek-V4.1 writes `<｜…｜>` delimiters and Qwen3 writes
/// `<|…|>`. A kind names the structural class of a delimiter pair rather than
/// its spelling, so one vocabulary serves both — which is what a universal
/// grammar is for. Each kind below is observed in at least one checkpoint's
/// added tokens; the doc comment names the tokens it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MarkupNode {
    /// A role-bearing turn, which every other kind sits inside.
    ///
    /// Qwen3 opens it with `<|im_start|>` and closes it with `<|im_end|>`;
    /// DeepSeek-V4.1 uses `<｜begin▁of▁sentence｜>` for the first turn and
    /// `<｜end▁of▁sentence｜>` for the close. The role itself is a `role`
    /// attribute: both checkpoints carry `System`, `User`, and `Assistant`.
    Turn,
    /// A reasoning block that the turn may carry before its answer:
    /// ` thinking` … ` response` (Qwen3) or `<｜end▁of▁thinking｜>` as the close
    /// (DeepSeek-V4.1).
    Reasoning,
    /// A tool-call block: `<tool_call>` … `</tool_call>` (Qwen3) or
    /// `<｜tool▁calls▁begin｜>` … `<｜tool▁calls▁end｜>` (DeepSeek-V4.1),
    /// whose `<｜tool▁sep｜>` separates the calls inside it.
    ToolCall,
    /// A tool-result block: `<tool_response>` … `</tool_response>` (Qwen3) or
    /// `<｜tool▁outputs▁begin｜>` … `<｜tool▁outputs▁end｜>` (DeepSeek-V4.1).
    ToolResult,
    /// A search block, which only DeepSeek-V4.1 carries:
    /// `<｜search▁begin｜>` … `<｜search▁end｜>`, with `<｜end▁of▁query｜>` as the
    /// query terminator and `<｜extracted_url｜>` / `<｜read▁url｜>` naming what
    /// was read.
    Search,
    /// An image region: `<|vision_start|>` … `<|vision_end|>` around a run of
    /// `<|image_pad|>`, `<|video_pad|>`, or `<|vision_pad|>` placeholders in
    /// Qwen3, and `<｜rl▁image▁start｜>` / `<｜deepseek▁image｜>` in
    /// DeepSeek-V4.1, whose 128 000 … 128 999 `<｜place▁holder▁no▁N｜>` tokens
    /// are the one-thousand-slot image placeholder alphabet.
    Image,
    /// A reference span: `<|object_ref_start|>` … `<|object_ref_end|>` (Qwen3)
    /// or `<｜ref｜>` … `<｜/ref｜>` (DeepSeek-V4.1).
    Reference,
    /// A grounding box: `<|box_start|>` … `<|box_end|>` (Qwen3) or
    /// `<｜box｜>` … `<｜/box｜>` (DeepSeek-V4.1).
    Box,
    /// A grounding quadrilateral: `<|quad_start|>` … `<|quad_end|>` (Qwen3).
    Quad,
    /// A grounding point: `<｜point｜>` … `<｜/point｜>` (DeepSeek-V4.1).
    Point,
    /// A grounding polygon: `<｜polygon｜>` … `<｜/polygon｜>` (DeepSeek-V4.1).
    Polygon,
    /// A source-name side channel: `<|repo_name|>` and `<|file_sep|>` in
    /// Qwen3, `<｜begin▁of▁repo▁name｜>` / `<｜end▁of▁repo▁name｜>` and
    /// `<｜begin▁of▁file｜>` / `<｜end▁of▁file｜>` in DeepSeek-V4.1.
    Source,
}

impl MarkupNode {
    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Turn => 0x01,
            Self::Reasoning => 0x02,
            Self::ToolCall => 0x03,
            Self::ToolResult => 0x04,
            Self::Search => 0x05,
            Self::Image => 0x06,
            Self::Reference => 0x07,
            Self::Box => 0x08,
            Self::Quad => 0x09,
            Self::Point => 0x0A,
            Self::Polygon => 0x0B,
            Self::Source => 0x0C,
        };

        NodeType::dialect(DialectId::CHAT, type_id)
    }

    /// The spec name of this kind, for the notation and for tooling.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Turn => "Turn",
            Self::Reasoning => "Reasoning",
            Self::ToolCall => "ToolCall",
            Self::ToolResult => "ToolResult",
            Self::Search => "Search",
            Self::Image => "Image",
            Self::Reference => "Reference",
            Self::Box => "Box",
            Self::Quad => "Quad",
            Self::Point => "Point",
            Self::Polygon => "Polygon",
            Self::Source => "Source",
        }
    }

    /// The kind a spec name names, the inverse of [`MarkupNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Turn" => Self::Turn,
            "Reasoning" => Self::Reasoning,
            "ToolCall" => Self::ToolCall,
            "ToolResult" => Self::ToolResult,
            "Search" => Self::Search,
            "Image" => Self::Image,
            "Reference" => Self::Reference,
            "Box" => Self::Box,
            "Quad" => Self::Quad,
            "Point" => Self::Point,
            "Polygon" => Self::Polygon,
            "Source" => Self::Source,
            _ => return None,
        })
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::CHAT {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Turn,
            0x02 => Self::Reasoning,
            0x03 => Self::ToolCall,
            0x04 => Self::ToolResult,
            0x05 => Self::Search,
            0x06 => Self::Image,
            0x07 => Self::Reference,
            0x08 => Self::Box,
            0x09 => Self::Quad,
            0x0A => Self::Point,
            0x0B => Self::Polygon,
            0x0C => Self::Source,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::MarkupNode;
    use crate::{DialectId, NodeType};

    const ALL: [MarkupNode; 12] = [
        MarkupNode::Turn,
        MarkupNode::Reasoning,
        MarkupNode::ToolCall,
        MarkupNode::ToolResult,
        MarkupNode::Search,
        MarkupNode::Image,
        MarkupNode::Reference,
        MarkupNode::Box,
        MarkupNode::Quad,
        MarkupNode::Point,
        MarkupNode::Polygon,
        MarkupNode::Source,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::CHAT);
            assert_eq!(MarkupNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_through_the_type_ids() {
        for kind in ALL {
            assert_eq!(MarkupNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(MarkupNode::from_name("Nonsense"), None);
    }

    #[test]
    fn type_ids_are_private_to_the_dialect() {
        let ids: Vec<u8> = ALL.iter().map(|kind| kind.node_type().type_id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(ids.len(), unique.len());

        let foreign = MarkupNode::Turn.node_type();
        assert_eq!(MarkupNode::from_type(NodeType::core(foreign.type_id)), None);
        assert_eq!(
            MarkupNode::from_type(NodeType::dialect(DialectId::CHAT, 0x7F)),
            None
        );
    }
}
