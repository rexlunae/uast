// Not serializable: `syn` does not provide serde support for its syntax tree.
#[derive(Debug, Clone)]
pub struct RustAst {
    pub file: syn::File,
}
