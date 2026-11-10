/// What a gRPC message that went past the end of one DATA frame still owes
/// from the next frames of its stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Owed {
    /// The first bytes of its five-byte prefix, and the rest still to come.
    Prefix(Vec<u8>),
    /// This many bytes of its message.
    Body(usize),
}
