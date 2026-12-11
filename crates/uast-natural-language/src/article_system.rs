use serde::{Deserialize, Serialize};

/// Whether a language uses grammatical articles (such as English *the*, Spanish
/// *el/la*, German *der/die/das*) or marks definiteness without articles
/// (Russian, Japanese, Chinese, Korean, Indonesian, Swahili).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ArticleSystem {
    /// The language uses grammatical articles.
    #[default]
    Definite,
    /// The language has no grammatical articles; a source definite article is
    /// omitted rather than forced into an unrelated particle or demonstrative.
    None,
}

impl ArticleSystem {
    /// Whether this language has grammatical articles.
    pub const fn has_articles(self) -> bool {
        matches!(self, Self::Definite)
    }
}
