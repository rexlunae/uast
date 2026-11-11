//! What a run of literal text is in its host program.

use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The part a run of text plays in the program that holds it.
///
/// A string literal, a comment and a docstring can all hold another language
/// (prose, SQL, a format string, a regular expression), and a reader uses the
/// role to decide what to look for: a comment is read as prose, a string only
/// when it looks like prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentRole {
    /// The value of a string literal.
    String,
    /// A string literal that documents the module, class or function it opens.
    Docstring,
    /// The text of an ordinary comment, without its markers.
    Comment,
    /// The text of a documentation comment (`///`, `//!`, `/** */`), without
    /// its markers.
    DocComment,
}

impl ContentRole {
    /// The role's name as it is written in a `content_role` attribute.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Docstring => "docstring",
            Self::Comment => "comment",
            Self::DocComment => "doc_comment",
        }
    }

    /// Whether the text documents or annotates code rather than being a value
    /// the program uses.
    pub const fn is_commentary(self) -> bool {
        !matches!(self, Self::String)
    }
}

impl fmt::Display for ContentRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ContentRole {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "string" => Ok(Self::String),
            "docstring" => Ok(Self::Docstring),
            "comment" => Ok(Self::Comment),
            "doc_comment" => Ok(Self::DocComment),
            other => Err(format!("unknown content role `{other}`")),
        }
    }
}
