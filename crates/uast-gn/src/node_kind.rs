use uast_core::NodeType;

/// The kind of a node of a GN syntax tree, kept in its `syntax_kind`
/// attribute. Each maps to the nearest node type of the core vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// A whole file: its statements.
    File,
    /// `{ statements }`: the body of a call or condition, or a scope value.
    Block,
    /// `lvalue = expr`, `+=` or `-=`.
    Assignment,
    /// `name(arguments)`, with a block after it when it has one.
    Call,
    /// `( expr, ... )` of a call.
    Arguments,
    /// `if (expr) { ... } else ...`.
    Condition,
    /// `[ expr, ... ]`.
    List,
    /// `expr.identifier`.
    ScopeAccess,
    /// `expr[expr]`.
    ArrayAccess,
    /// `expr op expr`.
    Binary,
    /// `!expr`.
    Unary,
    /// `( expr )`.
    Parenthesized,
    Identifier,
    Integer,
    String,
    /// `true` or `false`.
    Boolean,
    /// `if` or `else`.
    Keyword,
    Operator,
    Punctuation,
    Comment,
}

impl NodeKind {
    const ALL: [Self; 20] = [
        Self::File,
        Self::Block,
        Self::Assignment,
        Self::Call,
        Self::Arguments,
        Self::Condition,
        Self::List,
        Self::ScopeAccess,
        Self::ArrayAccess,
        Self::Binary,
        Self::Unary,
        Self::Parenthesized,
        Self::Identifier,
        Self::Integer,
        Self::String,
        Self::Boolean,
        Self::Keyword,
        Self::Operator,
        Self::Punctuation,
        Self::Comment,
    ];

    /// The kind's name, as the `syntax_kind` attribute holds it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Block => "block",
            Self::Assignment => "assignment",
            Self::Call => "call",
            Self::Arguments => "arguments",
            Self::Condition => "condition",
            Self::List => "list",
            Self::ScopeAccess => "scope_access",
            Self::ArrayAccess => "array_access",
            Self::Binary => "binary",
            Self::Unary => "unary",
            Self::Parenthesized => "parenthesized",
            Self::Identifier => "identifier",
            Self::Integer => "integer",
            Self::String => "string",
            Self::Boolean => "boolean",
            Self::Keyword => "keyword",
            Self::Operator => "operator",
            Self::Punctuation => "punctuation",
            Self::Comment => "comment",
        }
    }

    /// The kind named `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The core node type a node of this kind has.
    pub const fn node_type(self) -> NodeType {
        match self {
            Self::File => NodeType::MODULE,
            Self::Block => NodeType::BLOCK,
            Self::Assignment => NodeType::ASSIGNMENT,
            Self::Call => NodeType::CALL,
            Self::Condition => NodeType::IF,
            Self::List => NodeType::ARRAY,
            Self::Identifier => NodeType::NAME,
            Self::Integer => NodeType::NUMBER,
            Self::String => NodeType::STRING,
            Self::Boolean => NodeType::BOOLEAN,
            Self::Keyword | Self::Operator | Self::Punctuation | Self::Comment => NodeType::TOKEN,
            Self::Arguments
            | Self::ScopeAccess
            | Self::ArrayAccess
            | Self::Binary
            | Self::Unary
            | Self::Parenthesized => NodeType::GROUP,
        }
    }

    /// Whether nodes of this kind are tokens (leaves).
    pub const fn is_token(self) -> bool {
        matches!(
            self,
            Self::Identifier
                | Self::Integer
                | Self::String
                | Self::Boolean
                | Self::Keyword
                | Self::Operator
                | Self::Punctuation
                | Self::Comment
        )
    }
}
