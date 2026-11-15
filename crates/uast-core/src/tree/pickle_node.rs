//! The node vocabulary of the pickle dialect (registry id 34).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of the pickle dialect.
///
/// A pickle is a program for a stack machine, and what it means is the
/// object graph its opcodes build. So the tree is that graph and not the
/// opcodes: a value is a node, a container holds its elements as children,
/// a class or function is a `Global`, an object is the `Call`, `New` or
/// `Instance` that makes it followed by its fills (`Extend`, `Update`,
/// `Build`, `Effect`), and a second use of a shared or recursive object is a
/// `Ref` to the node that defines it. `uast-pickle` reads opcodes into this
/// tree and writes it back as opcodes, and an interpreter reads values out of
/// it, whichever language it runs.
///
/// A pickle is binary, so the nodes carry empty spans and their values as
/// attributes, as the container dialects do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PickleNode {
    /// One pickle: the value its opcodes build, read up to its `STOP`. Carries `protocol`, the one its `PROTO` names (0 when it names none).
    Pickle,
    /// Python's `None`.
    None,
    /// A boolean. Carries `value`.
    Bool,
    /// An integer. Carries `value` when it fits 64 bits, and otherwise `digits`, its decimal digits with a sign.
    Int,
    /// A double. Carries `bits`, its IEEE 754 bits, so every value (a NaN's payload, a negative zero) is kept exactly.
    Float,
    /// Text. Carries `value`.
    Str,
    /// A string of bytes. Carries `latin1`, the bytes as the characters U+0000 to U+00FF, one each.
    Bytes,
    /// A mutable string of bytes (`BYTEARRAY8`). Carries `latin1`, as `Bytes` does.
    ByteArray,
    /// A tuple of its children.
    Tuple,
    /// A list of its children. Carries `batches` when its items were added otherwise than CPython adds them (one at a time in protocol 0, a thousand at a time from 1 on): the opcodes that added them, in order, separated by spaces: `1` for `APPEND` or `SETITEM`, `[n]` for `APPENDS` or `SETITEMS` of n, `(n)` first for `LIST` or `DICT` made with n.
    List,
    /// A dict of its `Entry` children, in order. Carries `batches` when its items were added otherwise than CPython adds them (one at a time in protocol 0, a thousand at a time from 1 on): the opcodes that added them, in order, separated by spaces: `1` for `APPEND` or `SETITEM`, `[n]` for `APPENDS` or `SETITEMS` of n, `(n)` first for `LIST` or `DICT` made with n.
    Dict,
    /// One key and its value: in a `Dict`, or in an `Update`.
    Entry,
    /// A set of its children.
    Set,
    /// A frozen set of its children.
    FrozenSet,
    /// A name a module defines: a class or a function the pickle calls. Carries `module` and `name`, which may be dotted.
    Global,
    /// The result of calling its first child with the `Tuple` that is its second (`REDUCE`), then its fills.
    Call,
    /// An object made by its class's `__new__`: the class, the arguments, `Keywords` when there are any (`NEWOBJ`, `NEWOBJ_EX`), then its fills.
    New,
    /// The keyword arguments of a `New`: one `Dict`.
    Keywords,
    /// An object made by calling its class, or by its `__new__` when there are no arguments (`INST`, `OBJ`, protocols 0 and 1), then its fills.
    Instance,
    /// A fill: items appended to the object it is in (`APPENDS` onto an object that is not a plain list). Carries `batches` when its items were added otherwise than CPython adds them (one at a time in protocol 0, a thousand at a time from 1 on): the opcodes that added them, in order, separated by spaces: `1` for `APPEND` or `SETITEM`, `[n]` for `APPENDS` or `SETITEMS` of n, `(n)` first for `LIST` or `DICT` made with n.
    Extend,
    /// A fill: `Entry` children set on the object it is in (`SETITEMS` onto an object that is not a plain dict). Carries `batches` when its items were added otherwise than CPython adds them (one at a time in protocol 0, a thousand at a time from 1 on): the opcodes that added them, in order, separated by spaces: `1` for `APPEND` or `SETITEM`, `[n]` for `APPENDS` or `SETITEMS` of n, `(n)` first for `LIST` or `DICT` made with n.
    Update,
    /// A fill: the object's state, given to its `__setstate__` or put in its attributes (`BUILD`).
    Build,
    /// A fill: a call made for its effect on the object, whose result is dropped: its callable and its arguments, which hold the object (a reduce's state setter).
    Effect,
    /// The object another node defines, again. Carries `target`, that node: a pickle is a graph, and a second use of a shared or recursive object is a reference to the first.
    Ref,
    /// An object the pickle names by a persistent id, its child, for the program to find (`PERSID`, `BINPERSID`).
    Persistent,
    /// A global registered by number in `copyreg`'s extension registry (`EXT1`, `EXT2`, `EXT4`). Carries `code`.
    Extension,
    /// An out-of-band buffer, the next one given to the unpickler (`NEXT_BUFFER`). Carries `index`, its place among them, and `readonly`.
    Buffer,
}

impl PickleNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 27] = [
        Self::Pickle,
        Self::None,
        Self::Bool,
        Self::Int,
        Self::Float,
        Self::Str,
        Self::Bytes,
        Self::ByteArray,
        Self::Tuple,
        Self::List,
        Self::Dict,
        Self::Entry,
        Self::Set,
        Self::FrozenSet,
        Self::Global,
        Self::Call,
        Self::New,
        Self::Keywords,
        Self::Instance,
        Self::Extend,
        Self::Update,
        Self::Build,
        Self::Effect,
        Self::Ref,
        Self::Persistent,
        Self::Extension,
        Self::Buffer,
    ];

    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pickle => "Pickle",
            Self::None => "None",
            Self::Bool => "Bool",
            Self::Int => "Int",
            Self::Float => "Float",
            Self::Str => "Str",
            Self::Bytes => "Bytes",
            Self::ByteArray => "ByteArray",
            Self::Tuple => "Tuple",
            Self::List => "List",
            Self::Dict => "Dict",
            Self::Entry => "Entry",
            Self::Set => "Set",
            Self::FrozenSet => "FrozenSet",
            Self::Global => "Global",
            Self::Call => "Call",
            Self::New => "New",
            Self::Keywords => "Keywords",
            Self::Instance => "Instance",
            Self::Extend => "Extend",
            Self::Update => "Update",
            Self::Build => "Build",
            Self::Effect => "Effect",
            Self::Ref => "Ref",
            Self::Persistent => "Persistent",
            Self::Extension => "Extension",
            Self::Buffer => "Buffer",
        }
    }

    /// The kind a spec name names, the inverse of [`PickleNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The type id of this kind within the dialect.
    pub const fn type_id(self) -> u8 {
        match self {
            Self::Pickle => 0x01,
            Self::None => 0x02,
            Self::Bool => 0x03,
            Self::Int => 0x04,
            Self::Float => 0x05,
            Self::Str => 0x06,
            Self::Bytes => 0x07,
            Self::ByteArray => 0x08,
            Self::Tuple => 0x09,
            Self::List => 0x0A,
            Self::Dict => 0x0B,
            Self::Entry => 0x0C,
            Self::Set => 0x0D,
            Self::FrozenSet => 0x0E,
            Self::Global => 0x0F,
            Self::Call => 0x10,
            Self::New => 0x11,
            Self::Keywords => 0x12,
            Self::Instance => 0x13,
            Self::Extend => 0x14,
            Self::Update => 0x15,
            Self::Build => 0x16,
            Self::Effect => 0x17,
            Self::Ref => 0x18,
            Self::Persistent => 0x19,
            Self::Extension => 0x1A,
            Self::Buffer => 0x1B,
        }
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        NodeType::dialect(DialectId::PICKLE, self.type_id())
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::PICKLE {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.type_id() == node_type.type_id)
    }

    /// Whether this kind is a fill: a step applied to the object made by
    /// the node it is in, after the object is made.
    pub const fn is_fill(self) -> bool {
        matches!(
            self,
            Self::Extend | Self::Update | Self::Build | Self::Effect
        )
    }
}

#[cfg(test)]
mod tests {
    use super::PickleNode;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_their_type_ids_and_names() {
        for kind in PickleNode::ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::PICKLE);
            assert_eq!(PickleNode::from_type(node_type), Some(kind));
            assert_eq!(PickleNode::from_name(kind.name()), Some(kind));
        }
    }

    #[test]
    fn other_types_are_not_pickle_kinds() {
        assert_eq!(
            PickleNode::from_type(NodeType::dialect(DialectId::PICKLE, 0x7F)),
            None
        );
        assert_eq!(
            PickleNode::from_type(NodeType::dialect(DialectId::JSON, 0x01)),
            None
        );
        assert_eq!(PickleNode::from_name("Opcode"), None);
    }
}
