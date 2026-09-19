use serde::{Deserialize, Serialize};
use uast_core::{
    CharacterOccurrence, Document, Language, LanguagePath, LanguageTag, LexemeMatch,
    NaturalLanguageAnalysis, WordOccurrence, WritingSystem,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::Catalog;

/// Parses text down from a language family into a specific language, tagging
/// every word with its lexeme metadata along the way.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaturalLanguageParser;

impl NaturalLanguageParser {
    /// Parses text using the built-in catalog.
    pub fn parse(source: impl Into<String>) -> NaturalLanguageAnalysis {
        Self::parse_with(&Catalog::builtin(), source)
    }

    /// Parses text using `catalog`: words are segmented, matched against the
    /// lexicon, and the family-to-language-to-dialect path is resolved from
    /// the matches.
    pub fn parse_with(catalog: &Catalog, source: impl Into<String>) -> NaturalLanguageAnalysis {
        let source = source.into();
        let text = Document::new(source.clone());

        let mut words = Vec::new();
        for word in source.unicode_words() {
            words.push(WordOccurrence {
                word: word.to_string(),
                lexeme: catalog.match_word(word),
                characters: word
                    .chars()
                    .map(|character| CharacterOccurrence {
                        character: character.to_string(),
                        system: WritingSystem::of(character),
                        matched: None,
                    })
                    .collect(),
            });
        }

        let mut language_votes: Vec<(&LanguageTag, usize, usize)> = Vec::new();
        let mut dialect_votes: Vec<(&LanguageTag, usize, usize)> = Vec::new();

        for (index, occurrence) in words.iter().enumerate() {
            let Some(lexeme) = &occurrence.lexeme else {
                continue;
            };

            add_vote(&mut language_votes, &lexeme.language, index);
            if let Some(dialect) = &lexeme.dialect {
                add_vote(&mut dialect_votes, dialect, index);
            }
        }

        let path = winner(&language_votes).and_then(|code| {
            let language = catalog.language(code)?;
            let dialect = winner(&dialect_votes)
                .and_then(|tag| language.dialect(tag))
                .cloned();

            Some(LanguagePath {
                family: language.family.clone(),
                language: language.clone(),
                dialect,
            })
        });

        let mut words = words;
        if let Some(path) = &path {
            for occurrence in &mut words {
                for character in &mut occurrence.characters {
                    let Some(system) = &character.system else {
                        continue;
                    };
                    let Some(script) = path.language.script(system) else {
                        continue;
                    };

                    character.matched = script.character(&character.character).cloned();
                }
            }
        }

        NaturalLanguageAnalysis { text, path, words }
    }
}

fn add_vote<'a>(
    votes: &mut Vec<(&'a LanguageTag, usize, usize)>,
    tag: &'a LanguageTag,
    index: usize,
) {
    match votes.iter_mut().find(|(candidate, _, _)| *candidate == tag) {
        Some(entry) => entry.1 += 1,
        None => votes.push((tag, 1, index)),
    }
}

/// Picks the most-voted tag, breaking ties by the earliest occurrence.
fn winner<'a>(votes: &[(&'a LanguageTag, usize, usize)]) -> Option<&'a LanguageTag> {
    let mut best: Option<(&'a LanguageTag, usize, usize)> = None;

    for &(tag, count, first) in votes {
        let replace = match best {
            Some((_, best_count, best_first)) => {
                count > best_count || (count == best_count && first < best_first)
            }
            None => true,
        };

        if replace {
            best = Some((tag, count, first));
        }
    }

    best.map(|(tag, _, _)| tag)
}

#[cfg(test)]
mod tests {
    use super::NaturalLanguageParser;
    use uast_core::{
        CharacterCategory, ComponentRole, GrammaticalCategory, LanguageFamily, LanguageTag,
        WritingSystem,
    };

    #[test]
    fn parse_descends_from_family_to_language_and_dialect() {
        let analysis = NaturalLanguageParser::parse("The colour was learnt quickly.");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(path.family, LanguageFamily::IndoEuropean);
        assert_eq!(path.language.code, LanguageTag("en".to_string()));
        assert_eq!(path.language.name, "English");

        let dialect = path.dialect.expect("expected a dialect");
        assert_eq!(dialect.tag, LanguageTag("en-GB".to_string()));
        assert_eq!(dialect.name, "British English");

        let colour = &analysis.words[1];
        assert_eq!(colour.word, "colour");
        let lexeme = colour.lexeme.as_ref().expect("expected a lexeme match");
        assert_eq!(lexeme.headword, "color");
        assert_eq!(lexeme.language, LanguageTag("en".to_string()));
        assert_eq!(lexeme.dialect, Some(LanguageTag("en-GB".to_string())));
        assert_eq!(lexeme.category, None);

        let learnt = &analysis.words[3];
        let lexeme = learnt.lexeme.as_ref().expect("expected a lexeme match");
        assert_eq!(lexeme.headword, "learn");
        assert_eq!(lexeme.category, Some(GrammaticalCategory::PastTense));
        assert_eq!(lexeme.dialect, Some(LanguageTag("en-GB".to_string())));
    }

    #[test]
    fn canonical_spellings_resolve_without_a_dialect() {
        let analysis = NaturalLanguageParser::parse("The color was learned.");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(path.language.code, LanguageTag("en".to_string()));
        assert_eq!(path.dialect, None);

        let learned = &analysis.words[3];
        let lexeme = learned.lexeme.as_ref().expect("expected a lexeme match");
        assert_eq!(lexeme.headword, "learn");
        assert_eq!(lexeme.category, Some(GrammaticalCategory::PastTense));
        assert_eq!(lexeme.dialect, None);
    }

    #[test]
    fn american_participles_resolve_their_dialect() {
        let analysis = NaturalLanguageParser::parse("I have gotten the book.");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.dialect.map(|dialect| dialect.tag),
            Some(LanguageTag("en-US".to_string()))
        );

        let gotten = &analysis.words[2];
        let lexeme = gotten.lexeme.as_ref().expect("expected a lexeme match");
        assert_eq!(lexeme.category, Some(GrammaticalCategory::PastParticiple));
    }

    #[test]
    fn majority_dialect_wins_over_isolated_occurrences() {
        let analysis = NaturalLanguageParser::parse("color colour colour");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.dialect.map(|dialect| dialect.tag),
            Some(LanguageTag("en-GB".to_string()))
        );
    }

    #[test]
    fn tied_dialect_votes_favor_the_earliest_occurrence() {
        let analysis = NaturalLanguageParser::parse("gotten learnt");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.dialect.map(|dialect| dialect.tag),
            Some(LanguageTag("en-US".to_string()))
        );
    }

    #[test]
    fn other_families_resolve_from_the_lexicon() {
        let indonesian = NaturalLanguageParser::parse("rumah itu besar");
        assert_eq!(
            indonesian.path.as_ref().map(|path| &path.family),
            Some(&LanguageFamily::Austronesian)
        );

        let swahili = NaturalLanguageParser::parse("kitabu hiki ni kizuri");
        assert_eq!(
            swahili.path.as_ref().map(|path| &path.family),
            Some(&LanguageFamily::NigerCongo)
        );
        assert_eq!(
            swahili.path.as_ref().map(|path| &path.language.code),
            Some(&LanguageTag("sw".to_string()))
        );

        let arabic = NaturalLanguageParser::parse("كتاب جميل");
        assert_eq!(
            arabic.path.as_ref().map(|path| &path.family),
            Some(&LanguageFamily::AfroAsiatic)
        );

        let japanese = NaturalLanguageParser::parse("猫がいる");
        assert_eq!(
            japanese.path.as_ref().map(|path| &path.family),
            Some(&LanguageFamily::Japonic)
        );
        assert!(japanese.words.iter().any(|word| word.word == "猫"));
    }

    #[test]
    fn characters_resolve_to_the_language_script_inventories() {
        let analysis = NaturalLanguageParser::parse("La casa del niño");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(path.language.code, LanguageTag("es".to_string()));

        let nino = &analysis.words[3];
        assert_eq!(nino.word, "niño");
        let enye = nino
            .characters
            .iter()
            .find(|character| character.character == "ñ")
            .expect("expected the ñ character");
        assert_eq!(enye.system, Some(WritingSystem::Latin));

        let matched = enye.matched.as_ref().expect("expected ñ in the inventory");
        assert_eq!(matched.category, CharacterCategory::Letter);
        assert_eq!(matched.components.len(), 2);
        assert_eq!(matched.components[0].role, ComponentRole::Base);
        assert_eq!(matched.components[1].role, ComponentRole::Diacritic);

        let latin_only = analysis.words[0]
            .characters
            .iter()
            .all(|character| character.system == Some(WritingSystem::Latin));
        assert!(latin_only);
    }

    #[test]
    fn han_characters_carry_sub_character_components() {
        let analysis = NaturalLanguageParser::parse("猫がいる");

        let cat = analysis
            .words
            .iter()
            .find(|word| word.word == "猫")
            .expect("expected the cat word");

        let character = cat.characters[0]
            .matched
            .as_ref()
            .expect("expected 猫 in the inventory");
        assert_eq!(character.category, CharacterCategory::Logogram);
        assert_eq!(character.components.len(), 2);
        assert_eq!(character.components[0].role, ComponentRole::Radical);
        assert_eq!(character.components[1].role, ComponentRole::Base);
        assert_eq!(cat.characters[0].system, Some(WritingSystem::Han));

        let hiragana = analysis
            .words
            .iter()
            .find(|word| word.word == "が")
            .expect("expected the ga character");
        assert_eq!(hiragana.characters[0].system, Some(WritingSystem::Hiragana));
        assert!(hiragana.characters[0].matched.is_none());
    }

    #[test]
    fn unmatched_text_yields_no_path() {
        let analysis = NaturalLanguageParser::parse("xyzzy plugh");

        assert!(analysis.path.is_none());
        assert_eq!(analysis.words.len(), 2);
        assert!(analysis.words.iter().all(|word| word.lexeme.is_none()));
        assert_eq!(analysis.text.source, "xyzzy plugh");
    }

    #[test]
    fn empty_text_parses_to_an_empty_analysis() {
        let analysis = NaturalLanguageParser::parse("");

        assert!(analysis.words.is_empty());
        assert!(analysis.path.is_none());
        assert_eq!(analysis.text.source, "");
    }
}
