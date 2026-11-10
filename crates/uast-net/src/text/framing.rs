/// How an HTTP-shaped message's body is delimited.
pub(crate) enum Framing {
    /// It has none.
    None,
    /// `Content-Length` bytes.
    Length(usize),
    /// Chunks, ending with one of size zero.
    Chunked,
    /// Everything until the connection closes.
    Close,
}
