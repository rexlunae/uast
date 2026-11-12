//! What a `generated_file` collects from the metadata of what it depends
//! on.

/// What a generated_file collects: the metadata keys whose values it
/// gathers, the keys naming which dependencies to go into, and the
/// directory paths are made relative to, if any.
pub(crate) struct Walk<'a> {
    pub keys: &'a [String],
    pub walk: &'a [String],
    pub rebase: Option<&'a str>,
}
