use super::{Parameter, Qualifiers, RefQualifier, TypeName};

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionType {
    pub result: TypeName,
    pub parameters: Vec<Parameter>,
    pub variadic: bool,
    pub qualifiers: Qualifiers,
    /// `&` or `&&` after the parameters.
    pub reference: Option<RefQualifier>,
    pub noexcept: bool,
}
