use crate::language::writing::{Script, WritingSystem};
use crate::language::{Dialect, Glottocode, LanguageFamily, LanguageTag};
use serde::{Deserialize, Serialize};

/// A specific language inside a family, with the dialects and writing
/// systems recorded for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Language {
    pub name: String,
    pub code: LanguageTag,
    pub family: LanguageFamily,
    /// The language's place in the Glottolog tree, outermost first, below its
    /// family: Germanic, then West Germanic, and so on. Empty when not recorded.
    #[serde(default)]
    pub lineage: Vec<Glottocode>,
    pub dialects: Vec<Dialect>,
    pub scripts: Vec<Script>,
}

impl Language {
    /// Finds the dialect recorded under `tag`.
    pub fn dialect(&self, tag: &LanguageTag) -> Option<&Dialect> {
        self.dialects.iter().find(|dialect| &dialect.tag == tag)
    }

    /// Finds the writing system recorded under `system`.
    pub fn script(&self, system: &WritingSystem) -> Option<&Script> {
        self.scripts.iter().find(|script| &script.system == system)
    }
}

#[cfg(test)]
mod tests {
    use super::Language;
    use crate::language::writing::{
        Character, CharacterCategory, Script, ScriptKind, WritingSystem,
    };
    use crate::language::{Dialect, LanguageFamily, LanguageTag};

    #[test]
    fn languages_find_dialects_and_scripts() {
        let language = Language {
            name: "English".to_string(),
            code: "en".parse::<LanguageTag>().expect("valid language tag"),
            family: LanguageFamily::IndoEuropean,
            lineage: Vec::new(),
            dialects: vec![Dialect {
                name: "British English".to_string(),
                tag: "en-GB".parse::<LanguageTag>().expect("valid language tag"),
            }],
            scripts: vec![Script {
                system: WritingSystem::Latin,
                kind: ScriptKind::Alphabet,
                characters: vec![Character {
                    text: "a".to_string(),
                    name: None,
                    category: CharacterCategory::Letter,
                    components: Vec::new(),
                }],
            }],
        };

        assert_eq!(
            language
                .dialect(&"en-GB".parse::<LanguageTag>().expect("valid language tag"))
                .map(|dialect| &dialect.name),
            Some(&"British English".to_string())
        );
        assert!(
            language
                .dialect(&"en-FR".parse::<LanguageTag>().expect("valid language tag"))
                .is_none()
        );

        assert_eq!(
            language
                .script(&WritingSystem::Latin)
                .map(|script| script.kind),
            Some(ScriptKind::Alphabet)
        );
        assert!(language.script(&WritingSystem::Cyrillic).is_none());
    }
}
