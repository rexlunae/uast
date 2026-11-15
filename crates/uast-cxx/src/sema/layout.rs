use std::collections::HashMap;

use super::EntityId;

/// How a class is laid out in memory, for x86-64's Itanium C++ ABI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    /// `sizeof`, in bytes.
    pub size: u64,
    /// `alignof`, in bytes.
    pub align: u64,
    /// Where its data ends, in bits: what a class deriving from it may
    /// place members after, when it is not a POD.
    pub data_bits: u64,
    /// Each field's offset, in bits.
    pub fields: HashMap<EntityId, u64>,
    /// Each base's offset, in bytes, by the base class's definition.
    pub bases: Vec<(EntityId, u64)>,
    /// Whether it begins with a pointer to a virtual table.
    pub dynamic: bool,
    /// Whether it has no data: no fields, no virtual table, only empty
    /// bases.
    pub empty: bool,
    /// Where its data ends without its virtual bases, in bits: what it
    /// takes as a base of another class.
    pub nv_data_bits: u64,
    /// Its alignment without its virtual bases, in bytes.
    pub nv_align: u64,
    /// Its virtual bases, direct and inherited, by definition, in the
    /// order the most derived class places them.
    pub virtual_bases: Vec<EntityId>,
    /// How many of `bases`, first, are not virtual: the rest are its
    /// virtual bases, where the complete object puts them.
    pub nonvirtual_bases: usize,
}
