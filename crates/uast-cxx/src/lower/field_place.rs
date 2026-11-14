use crate::sema::TypeId;

/// Where a field is in its class: its offset in bits, its type, and, for
/// a bit-field, its width.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FieldPlace {
    pub(crate) bits: u64,
    pub(crate) ty: TypeId,
    pub(crate) width: Option<u32>,
}
