use uast_core::Span;
use uast_semantic::ValueType;

/// What a `FunctionDef` states about its own types: optional `type`
/// attributes on its parameters and an optional `returns` attribute. Gaps
/// are filled by inference before the program is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SignatureHints {
    pub(crate) parameters: Vec<Option<ValueType>>,
    pub(crate) returns: Option<ValueType>,
    pub(crate) span: Span,
}

impl SignatureHints {
    /// Reads a type spelling: the semantic IR's names, or Python's.
    pub(crate) fn parse_type(spelling: &str) -> Option<ValueType> {
        Some(match spelling {
            "Integer" | "integer" | "int" => ValueType::Integer,
            "Float" | "float" => ValueType::Float,
            "Boolean" | "boolean" | "bool" => ValueType::Boolean,
            "String" | "string" | "str" => ValueType::String,
            "Unit" | "unit" | "None" => ValueType::Unit,
            _ => return None,
        })
    }
}
