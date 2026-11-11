use std::path::Path;

/// Where the preprocessor reads files from, and who answers the compiler
/// queries the configuration does not.
pub trait Files {
    /// The bytes of the file at `path`, or `None` when there is no such
    /// file (the next directory is then tried).
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>>;

    /// The value of a compiler query (see [`Config::queries`]), such as the
    /// answer of the compiler being stood in for. By default none is known:
    /// `__is_identifier` is then 1 and every other query 0.
    fn query(&mut self, key: &str) -> std::io::Result<Option<i64>> {
        let _ = key;
        Ok(None)
    }
}
