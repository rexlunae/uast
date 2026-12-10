use crate::ConditionKind;

/// The name of a preprocessing directive, the word after the `#`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Directive {
    If,
    Ifdef,
    Ifndef,
    Elif,
    Elifdef,
    Elifndef,
    Else,
    Endif,
    Define,
    Undef,
    Include,
    IncludeNext,
    Import,
    Pragma,
    Error,
    Warning,
    Ident,
    Sccs,
    Line,
    /// A word that is no directive this preprocessor knows (or a line
    /// marker's number).
    Other,
}

impl Directive {
    /// The directive a name spells.
    pub(crate) fn from_name(name: &str) -> Directive {
        match name {
            "if" => Directive::If,
            "ifdef" => Directive::Ifdef,
            "ifndef" => Directive::Ifndef,
            "elif" => Directive::Elif,
            "elifdef" => Directive::Elifdef,
            "elifndef" => Directive::Elifndef,
            "else" => Directive::Else,
            "endif" => Directive::Endif,
            "define" => Directive::Define,
            "undef" => Directive::Undef,
            "include" => Directive::Include,
            "include_next" => Directive::IncludeNext,
            "import" => Directive::Import,
            "pragma" => Directive::Pragma,
            "error" => Directive::Error,
            "warning" => Directive::Warning,
            "ident" => Directive::Ident,
            "sccs" => Directive::Sccs,
            "line" => Directive::Line,
            _ => Directive::Other,
        }
    }

    /// The directive's spelling; `Other` has none of its own.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Directive::If => "if",
            Directive::Ifdef => "ifdef",
            Directive::Ifndef => "ifndef",
            Directive::Elif => "elif",
            Directive::Elifdef => "elifdef",
            Directive::Elifndef => "elifndef",
            Directive::Else => "else",
            Directive::Endif => "endif",
            Directive::Define => "define",
            Directive::Undef => "undef",
            Directive::Include => "include",
            Directive::IncludeNext => "include_next",
            Directive::Import => "import",
            Directive::Pragma => "pragma",
            Directive::Error => "error",
            Directive::Warning => "warning",
            Directive::Ident => "ident",
            Directive::Sccs => "sccs",
            Directive::Line => "line",
            Directive::Other => "",
        }
    }

    /// What a conditional directive tests, or `None` for other directives
    /// (and `#else`, which tests nothing).
    pub(crate) fn condition(self) -> Option<ConditionKind> {
        match self {
            Directive::If | Directive::Elif => Some(ConditionKind::If),
            Directive::Ifdef | Directive::Elifdef => Some(ConditionKind::Ifdef),
            Directive::Ifndef | Directive::Elifndef => Some(ConditionKind::Ifndef),
            _ => None,
        }
    }

    /// Whether this is `#include`, `#include_next` or `#import`.
    pub(crate) fn is_include(self) -> bool {
        matches!(
            self,
            Directive::Include | Directive::IncludeNext | Directive::Import
        )
    }

    /// Whether this directive, after a `#` at the start of a line, is one
    /// this preprocessor carries out apart from the conditionals' opening
    /// directives, which are read with the file's structure.
    pub(crate) fn is_carried_out(self) -> bool {
        !matches!(
            self,
            Directive::If | Directive::Ifdef | Directive::Ifndef | Directive::Other
        )
    }
}
