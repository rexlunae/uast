use super::*;

/// A `debug_struct`, `debug_tuple`, `debug_list`, `debug_set` or
/// `debug_map` being built.
pub struct DebugBuilder {
    pub kind: &'static str,
    pub name: String,
    pub formatter: Value,
    pub fields: RefCell<Vec<(Option<String>, Value)>>,
}
