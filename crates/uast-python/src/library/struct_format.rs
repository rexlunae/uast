use crate::library::struct_field::StructField;

/// A parsed `struct` format: its byte order, fields and total size.
pub(crate) struct StructFormat {
    pub little: bool,
    pub fields: Vec<StructField>,
    pub size: usize,
}
