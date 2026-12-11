use uast_core::{ConceptId, SyntacticWord};

/// The two words of a company designation read as one entity: the legal form
/// (*Общество с ограниченной ответственностью*, a limited liability company)
/// and the company's own name.
///
/// They are concepts in the shared semantic layer rather than source-language
/// spellings, recorded on [`SyntacticWord::concept`] (with legacy concept lemma
/// fallback for externally constructed trees).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CompanyPart {
    /// The legal form: a limited liability company.
    LegalForm,
    /// The company's own name, kept as written.
    Name,
}

impl CompanyPart {
    /// The shared concept identifier for this part.
    pub(crate) fn concept(self) -> ConceptId {
        match self {
            Self::LegalForm => ConceptId::LIMITED_LIABILITY_COMPANY,
            Self::Name => ConceptId::COMPANY_NAME,
        }
    }

    /// The legacy concept lemma kept for compatibility with callers inspecting
    /// `word.lemma`.
    pub(crate) fn lemma(self) -> &'static str {
        match self {
            Self::LegalForm => "limited_liability_company",
            Self::Name => "company_name",
        }
    }

    /// The part a word stands for, if it was read as one.
    pub(crate) fn of(word: &SyntacticWord) -> Option<Self> {
        [Self::LegalForm, Self::Name].into_iter().find(|part| {
            word.concept.as_ref() == Some(&part.concept())
                || word.lemma.as_deref() == Some(part.lemma())
        })
    }
}
