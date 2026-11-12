/// An expression's value category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// It names an object or function: `x`, `*p`, `a[i]`.
    LValue,
    /// It names an object whose resources may be taken: `std::move(x)`.
    XValue,
    /// It computes a value: `1`, `a + b`, `f()` returning by value.
    PRValue,
}
