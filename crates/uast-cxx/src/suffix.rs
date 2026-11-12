use crate::FunctionSuffix;
use crate::syntax::Tokens;

/// What follows a declarator's name: an array's bound or a function's
/// parameters.
pub(crate) enum Suffix {
    Array(Option<Tokens>),
    Function(FunctionSuffix),
}
