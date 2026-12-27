use crate::FunctionSignature;

/// A method declared on a named Go type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MethodDefinition {
    pub receiver_name: String,
    pub receiver_type: String,
    pub receiver_pointer: bool,
    pub name: String,
    pub signature: FunctionSignature,
}
