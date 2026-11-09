use std::fmt;
use uast_core::TreeError;

/// A document that is not well-formed XML, or one this reader refuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlError {
    /// The text ended inside a construct.
    UnexpectedEnd { expected: &'static str },
    /// The text at `offset` is not what the grammar allows there.
    Syntax {
        offset: usize,
        expected: &'static str,
    },
    /// An end tag names a different element from the start tag it closes.
    MismatchedTag { offset: usize },
    /// One start tag names the same attribute twice.
    DuplicateAttribute { offset: usize },
    /// A name uses a prefix no enclosing element declares.
    UndeclaredPrefix { offset: usize },
    /// A namespace declaration rebinds `xml` or `xmlns`, or binds another
    /// prefix to one of their namespaces.
    ReservedNamespace { offset: usize },
    /// A character reference names no legal XML character.
    InvalidCharacterReference { offset: usize },
    /// A character XML does not allow in a document.
    IllegalCharacter { offset: usize },
    /// Entity replacement text expands past the reader's bound.
    EntityExpansion { offset: usize },
    /// Elements nest deeper than the reader's bound.
    DepthLimit { depth: usize },
    /// The document has no root element.
    MissingRoot,
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd { expected } => write!(f, "the document ends; expected {expected}"),
            Self::Syntax { offset, expected } => write!(f, "byte {offset}: expected {expected}"),
            Self::MismatchedTag { offset } => {
                write!(f, "byte {offset}: the end tag does not match its start tag")
            }
            Self::DuplicateAttribute { offset } => {
                write!(
                    f,
                    "byte {offset}: the attribute is already given in this tag"
                )
            }
            Self::UndeclaredPrefix { offset } => {
                write!(f, "byte {offset}: the namespace prefix is not declared")
            }
            Self::ReservedNamespace { offset } => write!(
                f,
                "byte {offset}: the declaration rebinds a reserved prefix or namespace"
            ),
            Self::InvalidCharacterReference { offset } => {
                write!(
                    f,
                    "byte {offset}: the character reference names no XML character"
                )
            }
            Self::IllegalCharacter { offset } => {
                write!(f, "byte {offset}: XML does not allow this character")
            }
            Self::EntityExpansion { offset } => {
                write!(f, "byte {offset}: the entity expands past the limit")
            }
            Self::DepthLimit { depth } => write!(f, "elements nest deeper than {depth}"),
            Self::MissingRoot => f.write_str("the document has no root element"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for XmlError {}

impl From<TreeError> for XmlError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
