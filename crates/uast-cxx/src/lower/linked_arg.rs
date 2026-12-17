use super::linked_type::LinkedType;

/// A unit-independent description of a concrete template argument, carried
/// across translation units when linking an explicitly instantiated function
/// template.
pub(crate) enum LinkedArg {
    Integer(i128, LinkedType),
    Null,
    Address(String),
    Type(LinkedType),
    Pack(Vec<LinkedArg>),
}
