/// A constant of the input that the preprocessor kept by its name, not its
/// value (`#define BUFSIZE (4 * 1024)`; uast-preprocessor's
/// `Config::keep_constants`). Its uses read a Rust `const` of that name,
/// whose value is `value`.
///
/// A constant of the system's (`O_RDONLY`, from a header outside the input)
/// is not given here: it stays an undeclared name, reached through the
/// system by name when the Rust is generated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CConstant {
    pub name: String,
    /// The value as C: an expression of literals, with no names in it.
    pub value: String,
}
