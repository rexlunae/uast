use crate::language::LanguageTag;
use serde::{Deserialize, Serialize};

/// A regional or social variety of a language, identified by its name and
/// tag.
///
/// The region is the tag's region subtag, read through [`Dialect::region`];
/// it is not stored again beside the tag, where the two could disagree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialect {
    pub name: String,
    pub tag: LanguageTag,
}

impl Dialect {
    /// The region subtag of the dialect's tag, such as `GB` for `en-GB`.
    pub fn region(&self) -> Option<&str> {
        self.tag.region()
    }
}

#[cfg(test)]
mod tests {
    use super::Dialect;

    #[test]
    fn a_dialect_reads_its_region_from_its_tag() {
        let british = Dialect {
            name: "British English".into(),
            tag: "en-GB".parse().unwrap(),
        };
        assert_eq!(british.region(), Some("GB"));
        let scouse = Dialect {
            name: "Scouse".into(),
            tag: "en-x-scouse".parse().unwrap(),
        };
        assert_eq!(scouse.region(), None);
    }
}
