//! The universal AST tree spine (spec 0001).
//!
//! Arena-allocated, revision-friendly trees with the core node-type
//! vocabulary (spec 0001 §5.2), continuation holes, and structural
//! well-formedness checks. Types derive serde like the rest of the crate
//! (spec 0002); there is no separate serialization module.

mod arity;
#[cfg(test)]
mod arity_agreement_tests;
mod attribute_key;
mod attribute_name;
mod attribute_value;
mod binary_operator;
#[cfg(test)]
mod byte_order_tests;
mod cad_node;
mod cfb_node;
mod compact_error;
mod compact_field_id;
mod compact_kind;
mod compact_kind_cell;
mod compact_kind_id;
mod compact_node;
mod compact_options;
mod compact_source_marker;
#[cfg(test)]
mod compact_tests;
mod compact_tree;
mod compact_tree_wire;
mod compact_value;
mod compact_wire_node;
mod compact_wire_node_visitor;
mod compact_wire_part;
mod compact_wire_part_visitor;
mod compact_written_node;
mod dialect_id;
mod emitted;
mod ext4_node;
mod fat_node;
mod geo_node;
mod gguf_node;
mod gpt_node;
mod group_role;
mod iso9660_node;
mod language_bearing;
mod literal_kind;
mod loop_kind;
mod machine_node;
mod mapping_error;
mod markup_node;
mod math_rule;
mod mbr_node;
mod mesh_node;
mod node;
mod node_id;
mod node_type;
mod object_node;
mod parameter_kind;
mod pickle_node;
#[cfg(test)]
mod prop_tests;
mod qcow2_node;
mod safetensors_node;
mod span;
mod stream_effect;
#[cfg(test)]
mod token_children_tests;
mod token_kind;
mod tokenizer_node;
// The main type lives in a file beside its siblings, so the module name matches
// its parent by design: the primary type has its own file beside siblings.
#[cfg(test)]
mod embedded_language_tests;
mod squashfs_node;
#[allow(clippy::module_inception)]
mod tree;
mod tree_builder;
mod tree_error;
#[cfg(test)]
mod tree_review_tests;
mod unary_operator;
mod vdi_node;
mod vhd_node;
mod vhdx_node;
mod vmdk_node;
mod wire_node;
mod xml_node;

pub use arity::Arity;
pub use attribute_key::AttributeKey;
pub use attribute_name::AttributeName;
pub use attribute_value::AttributeValue;
pub use binary_operator::BinaryOperator;
pub use cad_node::CadNode;
pub use cfb_node::CfbNode;
pub use compact_error::CompactError;
pub use compact_field_id::CompactFieldId;
pub use compact_kind::CompactKind;
pub use compact_kind_id::CompactKindId;
pub use compact_node::CompactNode;
pub use compact_options::CompactOptions;
pub use compact_tree::CompactTree;
pub use dialect_id::DialectId;
pub use emitted::{
    Emitted, group, is_leaf_only, leaf, literal, name, role_group, structural, token,
};
pub use ext4_node::Ext4Node;
pub use fat_node::FatNode;
pub use geo_node::GeoNode;
pub use gguf_node::GgufNode;
pub use gpt_node::GptNode;
pub use group_role::GroupRole;
pub use iso9660_node::Iso9660Node;
pub use language_bearing::LanguageBearing;
pub use literal_kind::LiteralKind;
pub use loop_kind::LoopKind;
pub use machine_node::MachineNode;
pub use mapping_error::MappingError;
pub use markup_node::MarkupNode;
pub use math_rule::MathRule;
pub use mbr_node::MbrNode;
pub use mesh_node::MeshNode;
pub use node::Node;
pub use node_id::NodeId;
pub use node_type::NodeType;
pub use object_node::ObjectNode;
pub use parameter_kind::ParameterKind;
pub use pickle_node::PickleNode;
pub use qcow2_node::Qcow2Node;
pub use safetensors_node::SafetensorsNode;
pub use span::Span;
pub use squashfs_node::SquashfsNode;
pub use stream_effect::StreamEffect;
pub use token_kind::TokenKind;
pub use tokenizer_node::TokenizerNode;
pub use tree::Tree;
pub use tree_builder::TreeBuilder;
pub use tree_error::TreeError;
pub use unary_operator::UnaryOperator;
pub use vdi_node::VdiNode;
pub use vhd_node::VhdNode;
pub use vhdx_node::VhdxNode;
pub use vmdk_node::VmdkNode;
pub use wire_node::WireNode;
pub use xml_node::XmlNode;
