use super::DialectId;
use serde::{Deserialize, Serialize};

/// The identity of a node kind: a (dialect, type) pair (spec 0001 §4.2).
///
/// Dialect 0 is the core vocabulary fixed by spec 0001 §5.2; dialects
/// 1–255 are registry-assigned and own their type-id spaces privately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NodeType {
    pub dialect: DialectId,
    pub type_id: u8,
}

impl NodeType {
    /// The core dialect id, permanently reserved (dialect registry).
    pub const CORE_DIALECT: DialectId = DialectId::CORE;

    pub const ROOT: NodeType = Self::core(0x00);
    pub const GROUP: NodeType = Self::core(0x01);
    pub const TOKEN: NodeType = Self::core(0x02);
    pub const HOLE: NodeType = Self::core(0x03);
    pub const ERROR: NodeType = Self::core(0x04);

    pub const DISCOURSE: NodeType = Self::core(0x10);
    pub const HEADING: NodeType = Self::core(0x11);
    pub const PARAGRAPH: NodeType = Self::core(0x12);
    pub const SENTENCE: NodeType = Self::core(0x13);
    pub const CLAUSE: NodeType = Self::core(0x14);
    pub const PHRASE: NodeType = Self::core(0x15);
    pub const DISCOURSE_MARKER: NodeType = Self::core(0x16);
    pub const LIST: NodeType = Self::core(0x17);
    pub const LIST_ITEM: NodeType = Self::core(0x18);
    pub const QUOTATION: NodeType = Self::core(0x19);
    pub const DEFINITION: NodeType = Self::core(0x1A);
    pub const EMPHASIS: NodeType = Self::core(0x1B);
    /// One line of verse or other line-structured text: a typographic and
    /// metrical unit, not a semantic one. Its children are the clauses and
    /// words written on the line, so a line break survives reading.
    pub const LINE: NodeType = Self::core(0x1C);
    /// A group of `Line`s that white space alone separates from its
    /// neighbours: a stanza of verse, or one block of line-structured text.
    pub const STANZA: NodeType = Self::core(0x1D);

    pub const OBJECT: NodeType = Self::core(0x20);
    pub const MEMBER: NodeType = Self::core(0x21);
    pub const ARRAY: NodeType = Self::core(0x22);
    pub const STRING: NodeType = Self::core(0x23);
    pub const NUMBER: NodeType = Self::core(0x24);
    pub const BOOLEAN: NodeType = Self::core(0x25);
    pub const NULL: NodeType = Self::core(0x26);

    pub const MODULE: NodeType = Self::core(0x30);
    pub const FUNCTION_DEF: NodeType = Self::core(0x31);
    pub const CLASS_DEF: NodeType = Self::core(0x32);
    pub const BLOCK: NodeType = Self::core(0x33);
    pub const DECORATOR: NodeType = Self::core(0x34);
    pub const PARAMETER: NodeType = Self::core(0x35);
    pub const ASSIGNMENT: NodeType = Self::core(0x36);
    pub const CALL: NodeType = Self::core(0x37);
    pub const NAME: NodeType = Self::core(0x38);
    pub const LITERAL: NodeType = Self::core(0x39);
    pub const EXPRESSION_STATEMENT: NodeType = Self::core(0x3A);
    pub const RETURN: NodeType = Self::core(0x3B);
    pub const IF: NodeType = Self::core(0x3C);
    pub const LOOP: NodeType = Self::core(0x3D);
    pub const IMPORT: NodeType = Self::core(0x3E);
    pub const ARGUMENT: NodeType = Self::core(0x3F);

    pub const STREAM: NodeType = Self::core(0xF0);
    pub const BARRIER: NodeType = Self::core(0xF1);

    /// Builds a core-dialect node type.
    pub const fn core(type_id: u8) -> Self {
        Self {
            dialect: Self::CORE_DIALECT,
            type_id,
        }
    }

    /// Builds a node type in a registry-assigned dialect.
    pub const fn dialect(dialect: DialectId, type_id: u8) -> Self {
        Self { dialect, type_id }
    }

    /// Whether this type belongs to the core vocabulary.
    pub const fn is_core(self) -> bool {
        self.dialect.is_core()
    }

    /// The human-readable name of a core type, for tooling and for the
    /// `expect` attribute of holes. Dialect types have no core name.
    pub const fn name(self) -> Option<&'static str> {
        if !self.is_core() {
            return None;
        }
        match self.type_id {
            0x00 => Some("Root"),
            0x01 => Some("Group"),
            0x02 => Some("Token"),
            0x03 => Some("Hole"),
            0x04 => Some("Error"),
            0x10 => Some("Discourse"),
            0x11 => Some("Heading"),
            0x12 => Some("Paragraph"),
            0x13 => Some("Sentence"),
            0x14 => Some("Clause"),
            0x15 => Some("Phrase"),
            0x16 => Some("DiscourseMarker"),
            0x17 => Some("List"),
            0x18 => Some("ListItem"),
            0x19 => Some("Quotation"),
            0x1A => Some("Definition"),
            0x1B => Some("Emphasis"),
            0x1C => Some("Line"),
            0x1D => Some("Stanza"),
            0x20 => Some("Object"),
            0x21 => Some("Member"),
            0x22 => Some("Array"),
            0x23 => Some("String"),
            0x24 => Some("Number"),
            0x25 => Some("Boolean"),
            0x26 => Some("Null"),
            0x30 => Some("Module"),
            0x31 => Some("FunctionDef"),
            0x32 => Some("ClassDef"),
            0x33 => Some("Block"),
            0x34 => Some("Decorator"),
            0x35 => Some("Parameter"),
            0x36 => Some("Assignment"),
            0x37 => Some("Call"),
            0x38 => Some("Name"),
            0x39 => Some("Literal"),
            0x3A => Some("ExpressionStatement"),
            0x3B => Some("Return"),
            0x3C => Some("If"),
            0x3D => Some("Loop"),
            0x3E => Some("Import"),
            0x3F => Some("Argument"),
            0xF0 => Some("Stream"),
            0xF1 => Some("Barrier"),
            _ => None,
        }
    }

    /// Looks up a core type by its spec name, the inverse of
    /// `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Root" => Some(Self::core(0x00)),
            "Group" => Some(Self::core(0x01)),
            "Token" => Some(Self::core(0x02)),
            "Hole" => Some(Self::core(0x03)),
            "Error" => Some(Self::core(0x04)),
            "Discourse" => Some(Self::core(0x10)),
            "Heading" => Some(Self::core(0x11)),
            "Paragraph" => Some(Self::core(0x12)),
            "Sentence" => Some(Self::core(0x13)),
            "Clause" => Some(Self::core(0x14)),
            "Phrase" => Some(Self::core(0x15)),
            "DiscourseMarker" => Some(Self::core(0x16)),
            "List" => Some(Self::core(0x17)),
            "ListItem" => Some(Self::core(0x18)),
            "Quotation" => Some(Self::core(0x19)),
            "Definition" => Some(Self::core(0x1A)),
            "Emphasis" => Some(Self::core(0x1B)),
            "Line" => Some(Self::core(0x1C)),
            "Stanza" => Some(Self::core(0x1D)),
            "Object" => Some(Self::core(0x20)),
            "Member" => Some(Self::core(0x21)),
            "Array" => Some(Self::core(0x22)),
            "String" => Some(Self::core(0x23)),
            "Number" => Some(Self::core(0x24)),
            "Boolean" => Some(Self::core(0x25)),
            "Null" => Some(Self::core(0x26)),
            "Module" => Some(Self::core(0x30)),
            "FunctionDef" => Some(Self::core(0x31)),
            "ClassDef" => Some(Self::core(0x32)),
            "Block" => Some(Self::core(0x33)),
            "Decorator" => Some(Self::core(0x34)),
            "Parameter" => Some(Self::core(0x35)),
            "Assignment" => Some(Self::core(0x36)),
            "Call" => Some(Self::core(0x37)),
            "Name" => Some(Self::core(0x38)),
            "Literal" => Some(Self::core(0x39)),
            "ExpressionStatement" => Some(Self::core(0x3A)),
            "Return" => Some(Self::core(0x3B)),
            "If" => Some(Self::core(0x3C)),
            "Loop" => Some(Self::core(0x3D)),
            "Import" => Some(Self::core(0x3E)),
            "Argument" => Some(Self::core(0x3F)),
            "Stream" => Some(Self::core(0xF0)),
            "Barrier" => Some(Self::core(0xF1)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DialectId, NodeType};

    #[test]
    fn core_vocabulary_has_forty_two_types() {
        let all: Vec<NodeType> = (0x00..=0x04)
            .chain(0x10..=0x1B)
            .chain(0x20..=0x26)
            .chain(0x30..=0x3F)
            .chain(0xF0..=0xF1)
            .map(NodeType::core)
            .collect();
        assert_eq!(all.len(), 42);
        for node_type in all {
            assert!(node_type.name().is_some(), "unnamed: {node_type:?}");
        }
    }

    #[test]
    fn names_round_trip() {
        for type_id in [0x00u8, 0x02, 0x10, 0x1B, 0x20, 0x26, 0x30, 0x3F, 0xF0, 0xF1] {
            let node_type = NodeType::core(type_id);
            let name = node_type.name().expect("core types are named");
            assert_eq!(NodeType::from_name(name), Some(node_type));
        }
        assert_eq!(NodeType::from_name("Nonsense"), None);
    }

    #[test]
    fn dialect_types_are_not_core() {
        let node_type = NodeType::dialect(DialectId::RUST, 0x10);
        assert!(!node_type.is_core());
        assert_eq!(node_type.name(), None);
    }
}
