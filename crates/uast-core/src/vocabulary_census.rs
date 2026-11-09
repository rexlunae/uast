//! What a checkpoint's vocabulary enumerates.

use std::collections::HashSet;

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
    scalars: HashSet<char>,
    scripts: Vec<(WritingSystem, usize)>,
}

impl VocabularyCensus {
    /// Counts the scalars of a `tokenizer.json` document.
    ///
    /// The document must declare the `ByteLevel` pre-tokenizer, because its
    /// vocabulary keys are written in that alphabet; a document that declares
    /// anything else is rejected rather than counted as if it were ByteLevel.
    /// Added tokens are different: their `content` is literal text, so their
    /// scalars are read directly. A vocabulary key that is not valid UTF-8 — a
    /// fragment of a multi-byte scalar — is skipped, since its bytes only reach
    /// the model as part of a longer token.
    pub fn from_tokenizer_json(json: &str) -> Result<Self, LanguageError> {
        let document: Value = serde_json::from_str(json)
            .map_err(|error| LanguageError(format!("tokenizer.json: {error}")))?;
        if !declares_byte_level(&document) {
            return Err(LanguageError(
                "tokenizer.json does not declare a ByteLevel pre-tokenizer".into(),
            ));
        }

        let vocabulary = document
            .get("model")
            .and_then(|model| model.get("vocab"))
            .and_then(Value::as_object)
            .ok_or_else(|| LanguageError("tokenizer.json has no model.vocab".into()))?;

        let mut scalars: HashSet<char> = HashSet::new();
        for key in vocabulary.keys() {
            count_vocabulary_key(key, &mut scalars);
        }
        if let Some(added) = document.get("added_tokens").and_then(Value::as_array) {
            for token in added {
                if let Some(content) = token.get("content").and_then(Value::as_str) {
                    scalars.extend(content.chars());
                }
            }
        }

        Ok(Self::of_scalars(scalars))
    }

    /// The census of several checkpoints together: the union of their scalars.
    pub fn union(&self, other: &Self) -> Self {
        let mut scalars = self.scalars.clone();
        scalars.extend(other.scalars.iter().copied());
        Self::of_scalars(scalars)
    }

    /// The number of distinct scalars the vocabulary carries.
    pub fn scalars(&self) -> usize {
        self.scalars.len()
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

    /// Groups a scalar set by writing system.
    fn of_scalars(scalars: HashSet<char>) -> Self {
        let mut scripts: Vec<(WritingSystem, usize)> = Vec::new();
        for character in &scalars {
            let Some(system) = WritingSystem::of(*character) else {
                continue;
            };
            match scripts.iter_mut().find(|(known, _)| *known == system) {
                Some((_, count)) => *count += 1,
                None => scripts.push((system, 1)),
            }
        }
        scripts.sort_by(|left, right| {
            right
                .1
                .cmp(&left.1)
                .then(left.0.name().cmp(&right.0.name()))
                // Devin review: every `Other` script has no name, so without
                // the code two equal-count ones came out in hash order.
                .then_with(|| left.0.code().cmp(&right.0.code()))
        });

        Self { scalars, scripts }
    }
}

/// Whether the document declares the `ByteLevel` pre-tokenizer.
fn declares_byte_level(document: &Value) -> bool {
    fn search(value: &Value) -> bool {
        match value {
            Value::Object(fields) => {
                fields.get("type").and_then(Value::as_str) == Some("ByteLevel")
                    || fields.values().any(search)
            }
            Value::Array(items) => items.iter().any(search),
            Value::String(_) | Value::Number(_) | Value::Bool(_) | Value::Null => false,
        }
    }

    document.get("pre_tokenizer").is_some_and(search)
}

/// Adds every scalar of one vocabulary key, which the `ByteLevel` alphabet
/// writes as bytes.
fn count_vocabulary_key(token: &str, scalars: &mut HashSet<char>) {
    let bytes: Vec<u8> = token.chars().filter_map(byte_of).collect();
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return;
    };
    scalars.extend(text.chars());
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

    fn tokenizer_json(tokens: &[String], added: &[&str]) -> String {
        let mut vocabulary = serde_json::Map::new();
        for token in tokens {
            vocabulary.insert(token.clone(), serde_json::Value::from(0));
        }
        serde_json::json!({
            "model": { "vocab": vocabulary },
            "pre_tokenizer": { "type": "ByteLevel" },
            "added_tokens": added
                .iter()
                .map(|content| serde_json::json!({ "content": content }))
                .collect::<Vec<_>>(),
        })
        .to_string()
    }

    #[test]
    fn counts_the_scripts_a_vocabulary_carries() {
        let tokens = [encode("hi"), encode("猫"), encode("漢"), encode("α")];
        let census = VocabularyCensus::from_tokenizer_json(&tokenizer_json(&tokens, &[]))
            .expect("a vocabulary parses");

        assert_eq!(census.scalars(), 5);
        assert_eq!(census.count(&WritingSystem::Latin), 2);
        assert_eq!(census.count(&WritingSystem::Han), 2);
        assert_eq!(census.count(&WritingSystem::Greek), 1);
        assert!(!census.covers(&WritingSystem::Cyrillic));
        assert_eq!(census.scripts().len(), 3);
    }

    #[test]
    fn equal_counts_of_uncatalogued_scripts_order_by_code() {
        // Devin review: Adlam and Osage both lack a census name, so equal
        // counts used to surface in hash order.
        let tokens = [encode("\u{1E900}"), encode("\u{104B0}")];
        let census = VocabularyCensus::from_tokenizer_json(&tokenizer_json(&tokens, &[]))
            .expect("a vocabulary parses");
        let codes: Vec<String> = census
            .scripts()
            .iter()
            .map(|(system, _)| system.code().to_string())
            .collect();
        assert_eq!(codes, ["Adlm", "Osge"]);
    }

    #[test]
    fn added_tokens_are_literal_text() {
        // `added_tokens[].content` is literal, unlike a `ByteLevel` vocab key.
        let census = VocabularyCensus::from_tokenizer_json(&tokenizer_json(&[], &["猫"]))
            .expect("a vocabulary parses");

        assert_eq!(census.scalars(), 1);
        assert!(census.covers(&WritingSystem::Han));
    }

    #[test]
    fn a_union_of_checkpoints_adds_their_scalars() {
        let chinese = VocabularyCensus::from_tokenizer_json(&tokenizer_json(&[encode("猫")], &[]))
            .expect("a vocabulary parses");
        let greek = VocabularyCensus::from_tokenizer_json(&tokenizer_json(&[encode("α")], &[]))
            .expect("a vocabulary parses");

        let both = chinese.union(&greek);
        assert_eq!(both.scalars(), 2);
        assert!(both.covers(&WritingSystem::Han));
        assert!(both.covers(&WritingSystem::Greek));
    }

    #[test]
    fn a_document_without_a_vocabulary_is_an_error() {
        assert!(VocabularyCensus::from_tokenizer_json("{}").is_err());
        assert!(VocabularyCensus::from_tokenizer_json("not json").is_err());
    }

    #[test]
    fn a_document_that_is_not_byte_level_is_an_error() {
        let json = serde_json::json!({ "model": { "vocab": {} } }).to_string();
        assert!(VocabularyCensus::from_tokenizer_json(&json).is_err());
    }
}
