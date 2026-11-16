/// What ends a block of [`Memory`](super::memory::Memory): the block lives
/// as long as its holder does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
    /// The frame at this depth: the block ends when the frame does, as
    /// automatic storage and the value of an owner in a variable do.
    Frame(usize),
    /// The block that starts at this address, a part of which owns this
    /// one: the block ends when that one does, as what a record's field
    /// owns ends with the record.
    Block(u64),
}
