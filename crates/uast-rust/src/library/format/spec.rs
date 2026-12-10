use super::FormatKind;

/// How one `{}` of a format string says to show its argument.
#[derive(Debug, Clone, Default)]
pub struct Spec {
    pub fill: Option<char>,
    pub align: Option<char>,
    pub plus: bool,
    pub alternate: bool,
    pub zero: bool,
    pub width: Option<usize>,
    pub precision: Option<usize>,
    /// The trait the argument is shown through.
    pub kind: FormatKind,
}
