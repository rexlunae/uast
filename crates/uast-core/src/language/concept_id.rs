use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, fmt, str::FromStr};

/// A language-neutral semantic concept identifier: `<namespace>:<local>`.
///
/// Concepts sit in the shared semantic layer between source analysis and target
/// realization so that each language maps once to and from concepts (`O(N)`)
/// instead of maintaining a pairwise phrase table for every language pair
/// (`O(N^2)`).
///
/// The namespace names the ontology or vocabulary that defines the concept:
/// `uast:house` for built-in seed concepts, `wd:Q3947` for Wikidata items, or
/// `ili:i54935` for the Open Multilingual Wordnet Interlingual Index.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ConceptId(Cow<'static, str>);

impl ConceptId {
    /// A definite article (`the`, `el`, `der`).
    pub const DEFINITE_ARTICLE: Self = Self::uast("uast:definite_article");
    /// A predicative copula (`be`, `ser`, `sein`, `だ`, `是`, `이다`, `adalah`, `ni`, `كان`).
    pub const COPULA: Self = Self::uast("uast:copula");
    /// A limited liability company legal form.
    pub const LIMITED_LIABILITY_COMPANY: Self = Self::uast("uast:limited_liability_company");
    /// A company's proper name in a company designation.
    pub const COMPANY_NAME: Self = Self::uast("uast:company_name");

    /// A validated built-in concept spelled in this file.
    const fn uast(id: &'static str) -> Self {
        Self(Cow::Borrowed(id))
    }

    /// Constructs a validated `<namespace>:<local>` concept identifier.
    pub fn new(namespace: &str, local: &str) -> Result<Self, LanguageError> {
        format!("{namespace}:{local}").parse()
    }

    /// The full canonical identifier (`<namespace>:<local>`).
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The ontology or vocabulary namespace before `:`.
    pub fn namespace(&self) -> &str {
        self.0
            .split_once(':')
            .expect("ConceptId always contains ':'")
            .0
    }

    /// The concept identifier within its namespace, after `:`.
    pub fn local(&self) -> &str {
        self.0
            .split_once(':')
            .expect("ConceptId always contains ':'")
            .1
    }
}

impl FromStr for ConceptId {
    type Err = LanguageError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let Some((namespace, local)) = value.split_once(':') else {
            return Err(LanguageError(format!(
                "{value:?} is not a concept id: expected <namespace>:<local>"
            )));
        };
        let valid_namespace = namespace
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
            && namespace.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
            });
        let valid_local = !local.is_empty()
            && local
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'));
        if !valid_namespace || !valid_local {
            return Err(LanguageError(format!(
                "{value:?} is not a valid concept id"
            )));
        }
        Ok(Self(Cow::Owned(value.to_string())))
    }
}

impl TryFrom<String> for ConceptId {
    type Error = LanguageError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<ConceptId> for String {
    fn from(value: ConceptId) -> Self {
        value.0.into_owned()
    }
}

impl fmt::Display for ConceptId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::ConceptId;

    #[test]
    fn constants_parse_and_expose_namespace_and_local_name() {
        for concept in [
            ConceptId::DEFINITE_ARTICLE,
            ConceptId::COPULA,
            ConceptId::LIMITED_LIABILITY_COMPANY,
            ConceptId::COMPANY_NAME,
        ] {
            let parsed: ConceptId = concept.as_str().parse().expect("a built-in concept");
            assert_eq!(parsed, concept);
            assert_eq!(concept.namespace(), "uast");
            assert!(!concept.local().is_empty());
        }
    }

    #[test]
    fn external_ontology_ids_validate_and_round_trip() {
        for raw in [
            "uast:house",
            "wd:Q3947",
            "ili:i54935",
            "omw:03544360-n",
            "ns_1:a.b",
        ] {
            let id: ConceptId = raw.parse().expect("a valid concept id");
            assert_eq!(id.as_str(), raw);
            let json = serde_json::to_string(&id).expect("serializes");
            assert_eq!(json, format!("\"{raw}\""));
            let back: ConceptId = serde_json::from_str(&json).expect("deserializes");
            assert_eq!(back, id);
        }
        for bad in [
            "",
            "house",
            ":house",
            "uast:",
            "UAST:house",
            "1ns:house",
            "uast:a b",
            "uast:a:b",
        ] {
            assert!(
                bad.parse::<ConceptId>().is_err(),
                "{bad:?} must be rejected"
            );
        }
    }
}
