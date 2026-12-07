use uast_core::SyntacticWord;

/// The two words of a company designation read as one entity: the legal form
/// (*Общество с ограниченной ответственностью*, a limited liability company)
/// and the company's own name.
///
/// They are concepts rather than words of a lexicon, so the analysis records
/// each under a concept lemma that only this type writes and reads; the
/// spelling lives in [`CompanyPart::lemma`] and nowhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CompanyPart {
    /// The legal form: a limited liability company.
    LegalForm,
    /// The company's own name, kept as written.
    Name,
}

impl CompanyPart {
    /// The concept lemma the analysis carries for this part.
    pub(crate) fn lemma(self) -> &'static str {
        match self {
            Self::LegalForm => "limited_liability_company",
            Self::Name => "company_name",
        }
    }

    /// The part a word stands for, if it was read as one.
    pub(crate) fn of(word: &SyntacticWord) -> Option<Self> {
        [Self::LegalForm, Self::Name]
            .into_iter()
            .find(|part| word.lemma.as_deref() == Some(part.lemma()))
    }
}
