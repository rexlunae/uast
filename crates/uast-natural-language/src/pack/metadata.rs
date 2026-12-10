use serde::{Deserialize, Serialize};
use uast_core::LanguageTag;

/// Provenance and license metadata for an external [`LanguagePack`](super::LanguagePack).
///
/// Keeping license and source attribution on the pack separates MIT-licensed
/// crate code from external linguistic datasets (such as CC BY-SA treebanks,
/// UniMorph paradigms, or Wiktionary/Wikidata concept links).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackMetadata {
    /// Human-readable pack name (for example, `"Russian UniMorph + OMW"`).
    pub name: String,
    /// BCP 47 language or dialect tag this pack supplies.
    pub language: LanguageTag,
    /// Pack version string.
    pub version: String,
    /// SPDX identifier or license statement for the pack's linguistic data.
    pub license: String,
    /// Optional upstream provenance URL or citation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}
