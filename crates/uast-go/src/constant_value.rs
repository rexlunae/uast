/// A Go compile-time constant's value, kept by name for use in array
/// lengths and constant initializers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConstantValue {
    Int(i64),
    Float(String),
    Bool(bool),
    String(String),
}
