//! Whether a `tokenizer.json` and a GGUF container's tokenizer are the same tokenizer.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use uast_gguf::{GgufFile, GgufTokenType, GgufValue};

use crate::tokenizer_difference_kind::DifferenceKind;
use crate::tokenizer_report::Report;
use crate::{TokenizerDifference, TokenizerFile, TokenizerModelKind};

/// How many differences of one kind are listed before the rest are only counted.
///
/// A vocabulary shifted by one id differs at every id after it, and a report of 150 000 differences
/// says less than the first sixteen and a count.
pub(crate) const LISTED: usize = 16;

/// The comparison of a checkpoint's two tokenizers: `tokenizer.json` and the `tokenizer.ggml.*` keys.
///
/// Every checkpoint ships its tokenizer twice, and `AGENTS.md` calls a second representation of one
/// fact a defect even when both agree. The tree cannot drop either — each is what its file says — so
/// this is the smallest honest version: a check that reads both and says where they part. It needs
/// no node type and no attribute, because agreement is a property of two trees, not a fact in one.
///
/// What is compared is what decides the tokens a model sees: the algorithm, the token each id
/// addresses, the merge table in rank order, a Unigram model's piece scores, and whether each token
/// is special in both or in neither. Two things a converter
/// legitimately changes are not differences: a run of unused entries padding the container's
/// vocabulary out to the embedding width, and a user-defined token whose `▁` the converter wrote
/// back as the space it stands for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenizerAgreement {
    /// The differences found, the first [`LISTED`] of each kind in id or rank order.
    pub differences: Vec<TokenizerDifference>,
    /// How many further differences were found and not listed.
    pub unlisted: usize,
}

impl TokenizerAgreement {
    /// Compares a tokenizer document with the tokenizer a GGUF container states.
    pub fn compare(json: &TokenizerFile, gguf: &GgufFile) -> Self {
        let mut report = Report::default();

        let Some(tokens) = strings(gguf, "tokenizer.ggml.tokens") else {
            report.push(
                DifferenceKind::Vocabulary,
                TokenizerDifference::NoVocabulary,
            );
            return report.finish();
        };
        let model = gguf
            .metadata_value("tokenizer.ggml.model")
            .and_then(GgufValue::as_str);
        let model_agrees = match model {
            None => false,
            Some(name) => algorithms(name).is_none_or(|kinds| kinds.contains(&json.model)),
        };
        if !model_agrees {
            report.push(
                DifferenceKind::Vocabulary,
                TokenizerDifference::Model {
                    json: json.model,
                    gguf: model.map(str::to_string),
                },
            );
        }

        let types = gguf.token_types();
        let type_of = |id: usize| types.as_ref().and_then(|types| types.get(id).copied());

        // The document addresses a token through its vocabulary or through its added tokens, and an
        // added token at an id the vocabulary also uses is what that id produces.
        let mut addressed: BTreeMap<u32, &str> = json
            .vocab
            .iter()
            .map(|token| (token.id, token.text.as_str()))
            .collect();
        for token in &json.added_tokens {
            addressed.insert(token.id, token.content.as_str());
        }
        let json_size = addressed
            .last_key_value()
            .map_or(0, |(id, _)| *id as usize + 1);

        // A converter pads the vocabulary to the embedding's width with unused entries past the
        // last token the document addresses; those are not tokens, so they are not counted.
        let mut gguf_size = tokens.len();
        while gguf_size > json_size && type_of(gguf_size - 1) == Some(GgufTokenType::Unused) {
            gguf_size -= 1;
        }
        if json_size != gguf_size {
            report.push(
                DifferenceKind::Vocabulary,
                TokenizerDifference::VocabularySize {
                    json: json_size,
                    gguf: gguf_size,
                },
            );
        }

        for index in 0..json_size.max(gguf_size) {
            let Ok(id) = u32::try_from(index) else {
                break;
            };
            let ours = addressed.get(&id).copied();
            let theirs = tokens.get(index).copied();
            let kind = type_of(index);

            let agree = match (ours, theirs) {
                (Some(ours), Some(theirs)) => {
                    ours == theirs
                        || (kind == Some(GgufTokenType::UserDefined)
                            && ours.replace('\u{2581}', " ") == theirs)
                }
                // An unused entry where the document has no token is a hole kept in both.
                (None, Some(_)) => kind == Some(GgufTokenType::Unused),
                (Some(_), None) => false,
                (None, None) => true,
            };
            if !agree {
                report.push(
                    DifferenceKind::Token,
                    TokenizerDifference::Token {
                        id,
                        json: ours.map(str::to_string),
                        gguf: theirs.map(str::to_string),
                    },
                );
            }
        }

        // Special in the document must be special in the container, and a control token in the
        // container must be one the document calls special.
        let special: BTreeSet<u32> = json
            .added_tokens
            .iter()
            .filter(|token| token.special)
            .map(|token| token.id)
            .collect();
        for (id, content) in &addressed {
            let Some(kind) = type_of(*id as usize) else {
                continue;
            };
            let is_special = special.contains(id);
            let differs = if is_special {
                matches!(kind, GgufTokenType::Normal | GgufTokenType::Unused)
            } else {
                kind == GgufTokenType::Control
            };
            if differs {
                report.push(
                    DifferenceKind::Special,
                    TokenizerDifference::Special {
                        id: *id,
                        content: (*content).to_string(),
                        json: is_special,
                        gguf: kind,
                    },
                );
            }
        }

        if json.model == TokenizerModelKind::Unigram
            && let Some(scores) = gguf
                .metadata_value("tokenizer.ggml.scores")
                .and_then(GgufValue::elements)
        {
            for token in &json.vocab {
                let (Some(ours), Some(theirs)) = (
                    token.score_millionths,
                    scores
                        .get(token.id as usize)
                        .and_then(GgufValue::as_f32)
                        .map(|score| (f64::from(score) * 1e6).round() as i64),
                ) else {
                    continue;
                };
                // The container holds an f32, which keeps about seven digits: a score that
                // differs by less than its precision is the same score converted.
                let precision = 1 + theirs.unsigned_abs() / 4_000_000;
                if ours.abs_diff(theirs) > precision {
                    report.push(
                        DifferenceKind::Score,
                        TokenizerDifference::Score {
                            id: token.id,
                            json: ours,
                            gguf: theirs,
                        },
                    );
                }
            }
        }

        let merges = strings(gguf, "tokenizer.ggml.merges");
        let json_merges = json.model.uses_merges() && !json.merges.is_empty();
        match merges {
            Some(merges) if json_merges => {
                if json.merges.len() != merges.len() {
                    report.push(
                        DifferenceKind::Merge,
                        TokenizerDifference::MergeCount {
                            json: json.merges.len(),
                            gguf: merges.len(),
                        },
                    );
                }
                for rank in 0..json.merges.len().max(merges.len()) {
                    let ours = json.merges.get(rank).map(|merge| merge.joined());
                    let theirs = merges.get(rank).map(|merge| merge.to_string());
                    if ours != theirs {
                        report.push(
                            DifferenceKind::Merge,
                            TokenizerDifference::Merge {
                                rank,
                                json: ours,
                                gguf: theirs,
                            },
                        );
                    }
                }
            }
            Some(merges) if !merges.is_empty() => report.push(
                DifferenceKind::Merge,
                TokenizerDifference::MergesAbsent {
                    json: false,
                    gguf: true,
                },
            ),
            None if json_merges => report.push(
                DifferenceKind::Merge,
                TokenizerDifference::MergesAbsent {
                    json: true,
                    gguf: false,
                },
            ),
            _ => {}
        }

        report.finish()
    }

    /// Whether the two state the same tokenizer.
    pub fn agrees(&self) -> bool {
        self.differences.is_empty() && self.unlisted == 0
    }

    /// The first id whose token differs, which is where a shifted vocabulary starts to shift.
    pub fn first_token_difference(&self) -> Option<u32> {
        self.differences
            .iter()
            .find_map(|difference| match difference {
                TokenizerDifference::Token { id, .. } => Some(*id),
                _ => None,
            })
    }
}

/// The algorithms a container's `tokenizer.ggml.model` name can stand for, when the name is one
/// this check knows. `llama` is SentencePiece, which a `tokenizer.json` states as BPE or Unigram.
fn algorithms(name: &str) -> Option<&'static [TokenizerModelKind]> {
    Some(match name {
        "gpt2" => &[TokenizerModelKind::Bpe],
        "llama" => &[TokenizerModelKind::Bpe, TokenizerModelKind::Unigram],
        "bert" => &[TokenizerModelKind::WordPiece],
        "t5" => &[TokenizerModelKind::Unigram],
        _ => return None,
    })
}

/// The strings of an array the container states under `key`, when every element is one.
fn strings<'a>(gguf: &'a GgufFile, key: &str) -> Option<Vec<&'a str>> {
    gguf.metadata_value(key)?
        .elements()?
        .iter()
        .map(GgufValue::as_str)
        .collect()
}

#[cfg(test)]
mod tests {
    use uast_gguf::{GgufFile, GgufTokenType, GgufValue, GgufValueType};

    use super::{LISTED, TokenizerAgreement};
    use crate::{TokenizerDifference, TokenizerFile};

    /// A byte-pair document: five tokens, two merges, and a special token added past the vocabulary.
    fn document() -> TokenizerFile {
        TokenizerFile::parse(
            r#"{
                "version": "1.0",
                "added_tokens": [
                    {"id": 5, "content": "<|end|>", "single_word": false, "lstrip": false,
                     "rstrip": false, "normalized": false, "special": true}
                ],
                "model": {
                    "type": "BPE",
                    "vocab": {"t": 0, "h": 1, "e": 2, "th": 3, "the": 4},
                    "merges": ["t h", "th e"]
                }
            }"#,
        )
        .expect("the document reads")
    }

    fn array(element: GgufValueType, elements: Vec<GgufValue>) -> GgufValue {
        GgufValue::Array { element, elements }
    }

    /// The same tokenizer as the container states it, padded to eight entries.
    fn container(tokens: &[&str], types: &[GgufTokenType], merges: &[&str]) -> GgufFile {
        let strings = |values: &[&str]| {
            array(
                GgufValueType::String,
                values
                    .iter()
                    .map(|value| GgufValue::String(value.to_string()))
                    .collect(),
            )
        };

        GgufFile {
            version: 3,
            metadata: vec![
                (
                    "tokenizer.ggml.model".to_string(),
                    GgufValue::String("gpt2".to_string()),
                ),
                ("tokenizer.ggml.tokens".to_string(), strings(tokens)),
                (
                    "tokenizer.ggml.token_type".to_string(),
                    array(
                        GgufValueType::Int32,
                        types
                            .iter()
                            .map(|kind| GgufValue::Int32(kind.code() as i32))
                            .collect(),
                    ),
                ),
                ("tokenizer.ggml.merges".to_string(), strings(merges)),
            ],
            tensors: Vec::new(),
            alignment: 32,
            data_offset: 0,
        }
    }

    const TOKENS: [&str; 8] = ["t", "h", "e", "th", "the", "<|end|>", "[PAD6]", "[PAD7]"];
    const TYPES: [GgufTokenType; 8] = [
        GgufTokenType::Normal,
        GgufTokenType::Normal,
        GgufTokenType::Normal,
        GgufTokenType::Normal,
        GgufTokenType::Normal,
        GgufTokenType::Control,
        GgufTokenType::Unused,
        GgufTokenType::Unused,
    ];

    #[test]
    fn the_same_tokenizer_stated_twice_agrees() {
        let agreement =
            TokenizerAgreement::compare(&document(), &container(&TOKENS, &TYPES, &["t h", "th e"]));

        // The padding past the document's last id is not a token, so the sizes agree.
        assert!(agreement.agrees(), "{:?}", agreement.differences);
        assert_eq!(agreement.first_token_difference(), None);
    }

    #[test]
    fn an_edited_entry_is_reported_at_its_id() {
        let mut tokens = TOKENS;
        tokens[3] = "tx";
        let agreement =
            TokenizerAgreement::compare(&document(), &container(&tokens, &TYPES, &["t h", "th e"]));

        assert_eq!(
            agreement.differences,
            vec![TokenizerDifference::Token {
                id: 3,
                json: Some("th".to_string()),
                gguf: Some("tx".to_string()),
            }]
        );
        assert_eq!(agreement.first_token_difference(), Some(3));
    }

    #[test]
    fn a_vocabulary_that_ends_early_is_a_size_and_the_missing_ids() {
        let agreement = TokenizerAgreement::compare(
            &document(),
            &container(&TOKENS[..4], &TYPES[..4], &["t h", "th e"]),
        );

        assert_eq!(
            agreement.differences[0],
            TokenizerDifference::VocabularySize { json: 6, gguf: 4 }
        );
        assert_eq!(agreement.first_token_difference(), Some(4));
        assert_eq!(agreement.differences.len(), 3);
    }

    #[test]
    fn a_special_token_typed_as_ordinary_is_reported() {
        let mut types = TYPES;
        types[5] = GgufTokenType::Normal;
        let agreement =
            TokenizerAgreement::compare(&document(), &container(&TOKENS, &types, &["t h", "th e"]));

        assert_eq!(
            agreement.differences,
            vec![TokenizerDifference::Special {
                id: 5,
                content: "<|end|>".to_string(),
                json: true,
                gguf: GgufTokenType::Normal,
            }]
        );

        // The other way: an ordinary piece the container types as a control token.
        let mut types = TYPES;
        types[2] = GgufTokenType::Control;
        let agreement =
            TokenizerAgreement::compare(&document(), &container(&TOKENS, &types, &["t h", "th e"]));
        assert_eq!(
            agreement.differences,
            vec![TokenizerDifference::Special {
                id: 2,
                content: "e".to_string(),
                json: false,
                gguf: GgufTokenType::Control,
            }]
        );

        // And a special token the container keeps only as an unused slot.
        let mut types = TYPES;
        types[5] = GgufTokenType::Unused;
        let agreement =
            TokenizerAgreement::compare(&document(), &container(&TOKENS, &types, &["t h", "th e"]));
        assert!(matches!(
            agreement.differences.as_slice(),
            [TokenizerDifference::Special {
                id: 5,
                json: true,
                gguf: GgufTokenType::Unused,
                ..
            }]
        ));
    }

    #[test]
    fn a_different_algorithm_is_reported_even_when_the_strings_agree() {
        let mut gguf = container(&TOKENS, &TYPES, &["t h", "th e"]);
        gguf.metadata[0].1 = GgufValue::String("bert".to_string());
        let agreement = TokenizerAgreement::compare(&document(), &gguf);
        assert_eq!(
            agreement.differences,
            vec![TokenizerDifference::Model {
                json: crate::TokenizerModelKind::Bpe,
                gguf: Some("bert".to_string()),
            }]
        );

        // A name this check does not know says nothing; no name at all is a difference.
        gguf.metadata[0].1 = GgufValue::String("plamo2".to_string());
        assert!(TokenizerAgreement::compare(&document(), &gguf).agrees());
        gguf.metadata.remove(0);
        assert!(matches!(
            TokenizerAgreement::compare(&document(), &gguf)
                .differences
                .as_slice(),
            [TokenizerDifference::Model { gguf: None, .. }]
        ));
    }

    #[test]
    fn unigram_scores_are_compared_to_the_precision_the_container_keeps() {
        let json = TokenizerFile::parse(
            r#"{
                "model": {"type": "Unigram", "vocab": [["a", -1.5], ["aa", -2.25], ["b", -3.0]]}
            }"#,
        )
        .expect("the document reads");
        let scores = |values: [f32; 3]| {
            array(
                GgufValueType::Float32,
                values
                    .iter()
                    .map(|value| GgufValue::Float32(value.to_bits()))
                    .collect(),
            )
        };
        let mut gguf = container(&["a", "aa", "b"], &[GgufTokenType::Normal; 3], &[]);
        gguf.metadata[0].1 = GgufValue::String("t5".to_string());
        gguf.metadata.push((
            "tokenizer.ggml.scores".to_string(),
            scores([-1.5, -2.25, -3.0]),
        ));
        let agreement = TokenizerAgreement::compare(&json, &gguf);
        assert!(agreement.agrees(), "{:?}", agreement.differences);

        gguf.metadata.pop();
        gguf.metadata.push((
            "tokenizer.ggml.scores".to_string(),
            scores([-1.5, -3.0, -2.25]),
        ));
        assert_eq!(
            TokenizerAgreement::compare(&json, &gguf).differences,
            vec![
                TokenizerDifference::Score {
                    id: 1,
                    json: -2_250_000,
                    gguf: -3_000_000,
                },
                TokenizerDifference::Score {
                    id: 2,
                    json: -3_000_000,
                    gguf: -2_250_000,
                },
            ]
        );
    }

    #[test]
    fn a_user_defined_token_may_spell_its_marker_as_a_space() {
        let json = TokenizerFile::parse(
            r#"{"added_tokens": [
                    {"id": 1, "content": "▁hi", "single_word": false, "lstrip": false,
                     "rstrip": false, "normalized": true, "special": false}
                ],
                "model": {"type": "WordLevel", "vocab": {"a": 0}}}"#,
        )
        .expect("the document reads");
        let mut gguf = container(
            &["a", " hi"],
            &[GgufTokenType::Normal, GgufTokenType::UserDefined],
            &[],
        );
        // WordLevel has no container name this check knows, so the model is not compared.
        gguf.metadata[0].1 = GgufValue::String("none".to_string());

        assert!(TokenizerAgreement::compare(&json, &gguf).agrees());

        // The same rewrite on an ordinary piece is a different token.
        let gguf = container(&["a", " hi"], &[GgufTokenType::Normal; 2], &[]);
        assert_eq!(
            TokenizerAgreement::compare(&json, &gguf).first_token_difference(),
            Some(1)
        );
    }

    #[test]
    fn the_merge_tables_are_compared_rank_by_rank() {
        let agreement =
            TokenizerAgreement::compare(&document(), &container(&TOKENS, &TYPES, &["th e", "t h"]));

        assert_eq!(
            agreement.differences,
            vec![
                TokenizerDifference::Merge {
                    rank: 0,
                    json: Some("t h".to_string()),
                    gguf: Some("th e".to_string()),
                },
                TokenizerDifference::Merge {
                    rank: 1,
                    json: Some("th e".to_string()),
                    gguf: Some("t h".to_string()),
                },
            ]
        );

        let mut gguf = container(&TOKENS, &TYPES, &[]);
        gguf.metadata
            .retain(|(key, _)| key != "tokenizer.ggml.merges");
        assert_eq!(
            TokenizerAgreement::compare(&document(), &gguf).differences,
            vec![TokenizerDifference::MergesAbsent {
                json: true,
                gguf: false,
            }]
        );
    }

    #[test]
    fn a_container_with_no_vocabulary_says_so() {
        let mut gguf = container(&TOKENS, &TYPES, &[]);
        gguf.metadata.clear();

        assert_eq!(
            TokenizerAgreement::compare(&document(), &gguf).differences,
            vec![TokenizerDifference::NoVocabulary]
        );
    }

    #[test]
    fn a_shifted_vocabulary_lists_the_first_differences_and_counts_the_rest() {
        let tokens: Vec<String> = (0..100).map(|id| format!("t{id}")).collect();
        let vocab: Vec<String> = tokens
            .iter()
            .enumerate()
            .map(|(id, token)| format!("\"{token}\": {id}"))
            .collect();
        let json = TokenizerFile::parse(&format!(
            r#"{{"model": {{"type": "WordLevel", "vocab": {{{}}}}}}}"#,
            vocab.join(", ")
        ))
        .expect("the document reads");
        // The container drops the first token, so every id after it is off by one.
        let shifted: Vec<&str> = tokens[1..].iter().map(String::as_str).collect();
        let mut gguf = container(&shifted, &[GgufTokenType::Normal; 99], &[]);
        gguf.metadata[0].1 = GgufValue::String("none".to_string());

        let agreement = TokenizerAgreement::compare(&json, &gguf);
        assert_eq!(agreement.first_token_difference(), Some(0));
        // One size difference, then sixteen ids listed and the other eighty-four counted.
        assert_eq!(agreement.differences.len(), 1 + LISTED);
        assert_eq!(agreement.unlisted, 100 - LISTED);
        assert!(!agreement.agrees());
    }

    /// The checkpoints on this machine that ship both: `DeepSeek-V2-Lite` as a GGUF beside its
    /// `tokenizer.json`. Set `UAST_TOKENIZER_PAIR` to `<tokenizer.json>:<model.gguf>` to name another.
    #[test]
    #[ignore = "reads the checkpoints on this machine"]
    fn the_real_tokenizers_on_this_machine_agree() {
        let pair = std::env::var("UAST_TOKENIZER_PAIR").unwrap_or_else(|_| {
            "/tank/share/models/DeepSeek-V2-Lite/tokenizer.json:/tank/share/models/DeepSeek-V2-Lite.Q4_K_M.gguf"
                .to_string()
        });
        let Some((json_path, gguf_path)) = pair.split_once(':') else {
            panic!("UAST_TOKENIZER_PAIR is <tokenizer.json>:<model.gguf>");
        };
        let Ok(text) = std::fs::read_to_string(json_path) else {
            return;
        };
        let Ok(file) = std::fs::File::open(gguf_path) else {
            return;
        };
        let json = TokenizerFile::parse(&text).expect("the tokenizer document");
        let gguf =
            uast_gguf::GgufParser::read(std::io::BufReader::new(file)).expect("the container");

        let agreement = TokenizerAgreement::compare(&json, &gguf);
        assert!(
            agreement.agrees(),
            "{} differences, the first: {:?}",
            agreement.differences.len() + agreement.unlisted,
            agreement.differences.first().map(ToString::to_string)
        );
    }
}
