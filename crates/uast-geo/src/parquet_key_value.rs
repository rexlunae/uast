//! One key-value pair of a Parquet footer.

/// A `KeyValue` of the footer's metadata: the key and the value, each with
/// where its bytes start in the footer.
pub(crate) struct ParquetKeyValue {
    pub(crate) key: (usize, String),
    pub(crate) value: Option<(usize, String)>,
}
