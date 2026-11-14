/// A run of bytes a UTF-16 or UTF-32 decoding cannot read: where it
/// starts and ends, and why, in CPython's words.
pub(crate) struct WideError {
    pub start: usize,
    pub end: usize,
    pub reason: &'static str,
}
