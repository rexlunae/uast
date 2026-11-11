use uast_eval::Value;

/// Where a stream goes: captured, thrown away, written to a file, or
/// passed through to the program's own.
pub(crate) enum Sink {
    Capture,
    Discard,
    File(Value),
    Through,
}
