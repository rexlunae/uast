use uast_semantic::Expression;

/// Where an object an expression designates is.
#[derive(Debug, Clone)]
pub(crate) enum Lvalue {
    /// A scalar local held in its binding.
    Binding(String),
    /// Bytes in memory at an address.
    Memory(Expression),
}
