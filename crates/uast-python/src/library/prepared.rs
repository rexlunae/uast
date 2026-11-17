use crate::library::RunRequest;
use crate::library::bytes_methods::Handler;
use crate::library::encoding::Encoding;
use crate::library::sink::Sink;
use uast_eval::Value;

/// A program ready to run: what runs, and where its output goes.
pub(crate) struct Prepared {
    pub(crate) args: Value,
    pub(crate) request: RunRequest,
    /// Whether its errors go where its output does.
    pub(crate) merged: bool,
    pub(crate) stdout: Sink,
    pub(crate) stderr: Sink,
    /// How text is read and written, unless its streams are bytes.
    pub(crate) decoding: Option<(Encoding, Handler)>,
}
