//! One element of a Parquet footer's schema.

/// A `SchemaElement`: its name and how many children follow it.
pub(crate) struct ParquetSchemaElement {
    pub(crate) name: String,
    pub(crate) children: usize,
}
