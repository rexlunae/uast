use crate::lexer::Kind;

/// What a node of the preprocessor's syntax tree is. The tree spells it in
/// the node's `syntax_kind` attribute; past [`super::Reader`] it is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeKind {
    PreprocessingFile,
    Text,
    Unparsed,
    Directive,
    Conditional,
    Branch,
    Token(Kind),
}

impl NodeKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            NodeKind::PreprocessingFile => "preprocessing_file",
            NodeKind::Text => "text",
            NodeKind::Unparsed => "unparsed_text",
            NodeKind::Directive => "directive",
            NodeKind::Conditional => "conditional",
            NodeKind::Branch => "branch",
            NodeKind::Token(Kind::Ident) => "identifier",
            NodeKind::Token(Kind::Number) => "number",
            NodeKind::Token(Kind::Char) => "character",
            NodeKind::Token(Kind::Str) => "string",
            NodeKind::Token(Kind::Punct) => "punctuator",
            NodeKind::Token(Kind::HeaderName) => "header_name",
            NodeKind::Token(Kind::Other | Kind::Placemarker) => "other",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "preprocessing_file" => NodeKind::PreprocessingFile,
            "text" => NodeKind::Text,
            "unparsed_text" => NodeKind::Unparsed,
            "directive" => NodeKind::Directive,
            "conditional" => NodeKind::Conditional,
            "branch" => NodeKind::Branch,
            "identifier" => NodeKind::Token(Kind::Ident),
            "number" => NodeKind::Token(Kind::Number),
            "character" => NodeKind::Token(Kind::Char),
            "string" => NodeKind::Token(Kind::Str),
            "punctuator" => NodeKind::Token(Kind::Punct),
            "header_name" => NodeKind::Token(Kind::HeaderName),
            "other" => NodeKind::Token(Kind::Other),
            _ => return None,
        })
    }
}
