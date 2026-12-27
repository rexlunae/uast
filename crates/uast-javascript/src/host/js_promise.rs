use uast_eval::Value;

/// A JavaScript `Promise`, resolved eagerly to its value as Core ECMAScript
/// without an event loop needs.
pub(crate) struct JsPromise {
    pub(crate) value: Value,
    pub(crate) rejected: bool,
}
