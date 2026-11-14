/// A constant macro kept as its name in the unit
/// ([`crate::Config::keep_constants`]): an object-like macro whose
/// replacement is a literal, or an expression of literals and other such
/// macros in parentheses. The unit names it where the source used it, and
/// what it stands for is decided where the unit is translated: a constant
/// of the system's by its name, one of the input's by its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptConstant {
    pub name: String,
    /// The replacement, fully expanded, as C tokens separated by spaces;
    /// other kept constants in it are written by name.
    pub value: String,
    /// Where the name was written in the `#define` its first use read
    /// (another with the same value may follow): the file (an index into
    /// [`crate::Preprocessed::files`]) and byte offset.
    pub file: u32,
    pub offset: u32,
}
