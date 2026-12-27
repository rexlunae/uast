use crate::GoType;

/// The Go-level signature of a function or method.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionSignature {
    /// Each parameter's name and type; unnamed parameters have a
    /// deterministic placeholder name.
    pub parameters: Vec<(String, GoType)>,
    /// Each result's name, when it has one, and its type.
    pub results: Vec<(String, GoType)>,
}

impl FunctionSignature {
    /// The parameter types, in order.
    pub fn parameter_types(&self) -> Vec<GoType> {
        self.parameters.iter().map(|(_, ty)| ty.clone()).collect()
    }

    /// The result types, in order.
    pub fn result_types(&self) -> Vec<GoType> {
        self.results.iter().map(|(_, ty)| ty.clone()).collect()
    }
}
