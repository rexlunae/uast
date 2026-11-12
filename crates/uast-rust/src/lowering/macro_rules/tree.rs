/// One token tree of a macro's input or rules.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tree {
    Ident(String),
    /// A literal (number, string, character) or a lifetime, as written.
    Literal(String),
    /// A punctuation character; `joint` when the next one follows it with
    /// no space (`::`, `=>`).
    Punct(char, bool),
    Group(char, Vec<Tree>),
}
