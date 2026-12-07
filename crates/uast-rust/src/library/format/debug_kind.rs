/// Which of `Formatter`'s `debug_*` methods made a builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DebugKind {
    Struct,
    Tuple,
    List,
    Set,
    Map,
}

impl DebugKind {
    /// The kind the `Formatter` method `name` makes a builder of.
    pub fn from_method(name: &str) -> Option<Self> {
        Some(match name {
            "debug_struct" => Self::Struct,
            "debug_tuple" => Self::Tuple,
            "debug_list" => Self::List,
            "debug_set" => Self::Set,
            "debug_map" => Self::Map,
            _ => return None,
        })
    }
}
