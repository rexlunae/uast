//! What a checkpoint's vocabulary enumerates.

use std::collections::HashMap;

use serde_json::Value;

use crate::LanguageError;
use crate::WritingSystem;

/// The writing systems a checkpoint's vocabulary carries, and how many distinct
/// scalars each one holds.
///
/// A `tokenizer.json` lists every piece of text the model can produce, so its
/// scalars are the checkpoint's own enumeration of the scripts it covers: this
/// type counts that enumeration instead of trusting an outside script list.
/// [`WritingSystem`]'s ranges were built from the result, so the two agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VocabularyCensus {
    scalars: usize,
    scripts: Vec<(WritingSystem, usize)>,
}

impl VocabularyCensus {
    /// Counts the scalars of a `tokenizer.json` document.
    ///
    /// The vocabulary keys are written in the `ByteLevel` alphabet the file
    /// declares, so each key is decoded back to bytes and read as UTF-8 first;
    /// a key that is not valid UTF-8 (`[...]` byte fragments) is skipped, since
    /// its bytes reach the model only as part of a longer token.
    pub fn from_tokenizer_json(json: &str) -> Result<Self, LanguageError> {
        let document: Value = serde_json::from_str(json)
            .map_err(|error| LanguageError(format!("tokenizer.json: {error}")))?;

        let vocabulary = document
            .get("model")
            .and_then(|model| model.get("vocab"))
            .and_then(Value::as_object)
            .ok_or_else(|| LanguageError("tokenizer.json has no model.vocab".into()))?;

        let mut counts: HashMap<char, usize> = HashMap::new();
        for key in vocabulary.keys() {
            count_token(key, &mut counts);
        }
        if let Some(added) = document.get("added_tokens").and_then(Value::as_array) {
            for token in added {
                if let Some(content) = token.get("content").and_then(Value::as_str) {
                    count_token(content, &mut counts);
                }
            }
        }

        let mut scripts: Vec<(WritingSystem, usize)> = Vec::new();
        for character in counts.keys() {
            if let Some(system) = WritingSystem::of(*character) {
                match scripts.iter_mut().find(|(known, _)| *known == system) {
                    Some((_, count)) => *count += 1,
                    None => scripts.push((system, 1)),
                }
            }
        }
        scripts.sort_by(|left, right| {
            right
                .1
                .cmp(&left.1)
                .then(left.0.name().cmp(&right.0.name()))
        });

        Ok(Self {
            scalars: counts.len(),
            scripts,
        })
    }

    /// The number of distinct scalars the vocabulary carries.
    pub fn scalars(&self) -> usize {
        self.scalars
    }

    /// The scripts the vocabulary carries, most-represented first.
    pub fn scripts(&self) -> &[(WritingSystem, usize)] {
        &self.scripts
    }

    /// How many distinct scalars the vocabulary holds for `system`.
    pub fn count(&self, system: &WritingSystem) -> usize {
        self.scripts
            .iter()
            .find(|(known, _)| known == system)
            .map(|(_, count)| *count)
            .unwrap_or(0)
    }

    /// Whether the vocabulary holds any scalar of `system`.
    pub fn covers(&self, system: &WritingSystem) -> bool {
        self.count(system) > 0
    }
}

/// Adds every scalar of one vocabulary token to `counts`.
fn count_token(token: &str, counts: &mut HashMap<char, usize>) {
    let bytes: Vec<u8> = token.chars().filter_map(byte_of).collect();
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return;
    };
    for character in text.chars() {
        *counts.entry(character).or_insert(0) += 1;
    }
}

/// The byte a scalar of the `ByteLevel` alphabet stands for.
///
/// That pre-tokenizer writes every byte as one scalar: the printable ranges
/// `!`..`~`, `¡`..`¬` and `®`..`ÿ` stand for themselves, and the bytes they skip
/// are numbered upward from U+0100 in byte order.
fn byte_of(character: char) -> Option<u8> {
    if is_alphabet(character) {
        return Some(u32::from(character) as u8);
    }
    let index = usize::try_from(u32::from(character).checked_sub(u32::from('\u{100}'))?).ok()?;
    absent_bytes().nth(index)
}

/// Whether the alphabet spells this scalar as itself.
fn is_alphabet(character: char) -> bool {
    ('!'..='~').contains(&character)
        || ('¡'..='¬').contains(&character)
        || ('®'..='ÿ').contains(&character)
}

/// The bytes the alphabet does not spell as themselves, in byte order.
fn absent_bytes() -> impl Iterator<Item = u8> {
    (0..=u8::MAX).filter(|byte| !is_alphabet(char::from(*byte)))
}

/// The scalar the `ByteLevel` alphabet writes for `byte`, the inverse of
/// [`byte_of`]. Tests build their fixtures with it.
#[cfg(test)]
fn alphabet_char(byte: u8) -> char {
    if is_alphabet(char::from(byte)) {
        return char::from(byte);
    }
    let index = absent_bytes()
        .position(|absent| absent == byte)
        .unwrap_or(0);
    char::from_u32(u32::from('\u{100}') + index as u32).unwrap_or('\u{FFFD}')
}

#[cfg(test)]
mod tests {
    use super::{VocabularyCensus, alphabet_char};
    use crate::WritingSystem;

    /// A vocabulary key, as the `ByteLevel` pre-tokenizer writes it.
    fn encode(text: &str) -> String {
        text.bytes().map(alphabet_char).collect()
    }

    fn tokenizer_json(tokens: &[String]) -> String {
        let mut vocabulary = serde_json::Map::new();
        for token in tokens {
            vocabulary.insert(token.clone(), serde_json::Value::from(0));
        }
        serde_json::json!({ "model": { "vocab": vocabulary } }).to_string()
    }

    #[test]
    fn counts_the_scripts_a_vocabulary_carries() {
        let tokens = [encode("hi"), encode("猫"), encode("漢"), encode("α")];
        let census = VocabularyCensus::from_tokenizer_json(&tokenizer_json(&tokens))
            .expect("a vocabulary parses");

        assert_eq!(census.scalars(), 5);
        assert_eq!(census.count(&WritingSystem::Latin), 2);
        assert_eq!(census.count(&WritingSystem::Han), 2);
        assert_eq!(census.count(&WritingSystem::Greek), 1);
        assert!(!census.covers(&WritingSystem::Cyrillic));
        assert_eq!(census.scripts().len(), 3);
    }

    #[test]
    fn a_document_without_a_vocabulary_is_an_error() {
        assert!(VocabularyCensus::from_tokenizer_json("{}").is_err());
        assert!(VocabularyCensus::from_tokenizer_json("not json").is_err());
    }

    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn the_census_matches_a_checkpoints_vocabulary() {
        let Ok(json) = std::fs::read_to_string("/tank/share/models/qwen3-dense/tokenizer.json")
        else {
            return;
        };
        let census =
            VocabularyCensus::from_tokenizer_json(&json).expect("a checkpoint's tokenizer parses");

        // The numbers the writing-system census was generated from.
        assert!(census.scalars() >= 10_000, "{}", census.scalars());
        assert!(census.scripts().len() >= 60, "{}", census.scripts().len());
        assert!(census.count(&WritingSystem::Han) >= 5_000);
        assert!(census.count(&WritingSystem::Latin) >= 300);
    }
}
