use crate::InterfaceMethodDefinition;

/// A Go interface type declared at package scope.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InterfaceDefinition {
    pub name: String,
    pub methods: Vec<InterfaceMethodDefinition>,
}
