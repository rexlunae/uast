use crate::FunctionSignature;

/// One method an interface requires.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InterfaceMethodDefinition {
    pub name: String,
    pub signature: FunctionSignature,
}
