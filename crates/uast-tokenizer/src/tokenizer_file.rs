//! A tokenizer's configuration, read into the parts it declares.

use std::io::Read;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uast_core::{AttributeValue, NodeId, NodeType, Span, TokenizerNode, TreeBuilder, Uast};

use crate::{
    TokenizerAddedToken, TokenizerComponent, TokenizerComponentKind, TokenizerError,
    TokenizerLimits, TokenizerMerge, TokenizerModelKind, TokenizerStageRole, TokenizerToken,
};

/// A `tokenizer.json`, read into the facts it states.
///
/// The document is JSON, and what makes it a tokenizer rather than data is that its parts are a
/// closed set: a model kind, a vocabulary whose ids *are* how the model is addressed, a ranked merge
/// table, added tokens with seven flags each, and a pipeline of named components. A JSON tree holds
/// `"BPE"` as text and a vocabulary as entries whose ids are their positions in the document; this
/// holds the algorithm as a type and every token with the number that addresses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenizerFile {
    /// The version of the document's own format, when it states one.
    pub version: Option<String>,
    /// The algorithm the vocabulary is read by.
    pub model: TokenizerModelKind,
    /// The vocabulary, in id order.
    pub vocab: Vec<TokenizerToken>,
    /// The merge table, in rank order.
    pub merges: Vec<TokenizerMerge>,
    /// The tokens added on top of the vocabulary.
    pub added_tokens: Vec<TokenizerAddedToken>,
    /// The settings the model states besides its type, vocabulary and merges.
    ///
    /// `unk_token`, `byte_fallback`, `fuse_unk`, `dropout`, `continuing_subword_prefix`,
    /// `end_of_word_suffix` — every one of them changes what the tokenizer produces, and every one of
    /// them is on every document on this machine. They stay text pairs because which settings a model
    /// kind takes is that kind's business, the same as a component's parameters.
    pub model_parameters: Vec<(String, String)>,
    /// The stage that normalizes text before it is split.
    pub normalizer: Option<TokenizerComponent>,
    /// The stage that splits text into words.
    pub pre_tokenizer: Option<TokenizerComponent>,
    /// The stage that puts special tokens around a sequence.
    pub post_processor: Option<TokenizerComponent>,
    /// The stage that turns tokens back into text.
    pub decoder: Option<TokenizerComponent>,
    /// The reading limits the document sets.
    pub limits: TokenizerLimits,
}

impl TokenizerFile {
    /// Reads a tokenizer document from a stream.
    pub fn read<R: Read>(mut reader: R) -> Result<Self, TokenizerError> {
        let mut text = String::new();
        reader.read_to_string(&mut text).map_err(|error| {
            if error.kind() == std::io::ErrorKind::InvalidData {
                TokenizerError::Document {
                    message: "the document is not UTF-8".to_string(),
                }
            } else {
                TokenizerError::Io {
                    message: error.to_string(),
                }
            }
        })?;

        Self::parse(&text)
    }

    /// Reads a tokenizer document from its text.
    pub fn parse(text: &str) -> Result<Self, TokenizerError> {
        let document: Value =
            serde_json::from_str(text).map_err(|error| TokenizerError::Document {
                message: error.to_string(),
            })?;
        let document = document
            .as_object()
            .ok_or_else(|| TokenizerError::Document {
                message: "the document is not an object".to_string(),
            })?;

        let model = document
            .get("model")
            .and_then(Value::as_object)
            .ok_or_else(|| TokenizerError::Document {
                message: "the document names no model".to_string(),
            })?;
        let name =
            model
                .get("type")
                .and_then(Value::as_str)
                .ok_or_else(|| TokenizerError::Document {
                    message: "the model names no type".to_string(),
                })?;
        let kind =
            TokenizerModelKind::of_name(name).ok_or_else(|| TokenizerError::UnknownModel {
                name: name.to_string(),
            })?;

        let vocab = vocabulary(model.get("vocab"))?;
        let merges = merge_table(model.get("merges"))?;

        Ok(Self {
            version: document
                .get("version")
                .and_then(Value::as_str)
                .map(str::to_string),
            model: kind,
            vocab,
            merges,
            added_tokens: added_tokens(document.get("added_tokens"))?,
            model_parameters: model_parameters(model),
            normalizer: stage(document, "normalizer")?,
            pre_tokenizer: stage(document, "pre_tokenizer")?,
            post_processor: stage(document, "post_processor")?,
            decoder: stage(document, "decoder")?,
            limits: limits(document),
        })
    }

    /// The token the vocabulary addresses with `id`.
    pub fn token(&self, id: u32) -> Option<&TokenizerToken> {
        self.vocab.iter().find(|token| token.id == id)
    }

    /// The id the vocabulary gives `text`.
    pub fn id_of(&self, text: &str) -> Option<u32> {
        self.vocab
            .iter()
            .find(|token| token.text == text)
            .map(|token| token.id)
    }

    /// The added tokens whose flags change how they match.
    pub fn flagged_tokens(&self) -> Vec<&TokenizerAddedToken> {
        self.added_tokens
            .iter()
            .filter(|token| token.is_flagged())
            .collect()
    }
}

/// The vocabulary, which the format writes three ways.
///
/// A list means a token's id is its position; a map means the id is the value beside it; and a
/// **unigram** model writes a list of `[piece, score]` pairs, where the position is still the id and
/// the score is the piece's log-probability. All three are the same fact — a token and the number
/// that addresses it — so all three are read into the same list, in id order.
fn vocabulary(vocab: Option<&Value>) -> Result<Vec<TokenizerToken>, TokenizerError> {
    let mut tokens = Vec::new();

    // A piece is either the token itself or the token and its score.
    fn piece(entry: &Value) -> Result<(String, Option<i64>), TokenizerError> {
        match entry {
            Value::String(text) => Ok((text.clone(), None)),
            Value::Array(pair) if pair.len() == 2 => {
                let text = pair[0].as_str().ok_or_else(|| TokenizerError::Vocabulary {
                    message: "a unigram piece is not a string".to_string(),
                })?;
                let score = pair[1].as_f64().ok_or_else(|| TokenizerError::Vocabulary {
                    message: "a unigram piece has no score".to_string(),
                })?;

                Ok((text.to_string(), Some(scale(score))))
            }
            _ => Err(TokenizerError::Vocabulary {
                message: "a token in the list is neither a string nor a piece".to_string(),
            }),
        }
    }

    match vocab {
        Some(Value::Array(entries)) => {
            for (id, entry) in entries.iter().enumerate() {
                let id = u32::try_from(id).map_err(|_| TokenizerError::Vocabulary {
                    message: "the vocabulary is longer than an id can address".to_string(),
                })?;
                let (text, score_millionths) = piece(entry)?;

                tokens.push(TokenizerToken {
                    id,
                    text,
                    score_millionths,
                });
            }
        }
        Some(Value::Object(entries)) => {
            for (text, id) in entries {
                let id = id
                    .as_u64()
                    .and_then(|id| u32::try_from(id).ok())
                    .ok_or_else(|| TokenizerError::Vocabulary {
                        message: format!("the token {text:?} has no id"),
                    })?;
                tokens.push(TokenizerToken {
                    id,
                    text: text.clone(),
                    score_millionths: None,
                });
            }
        }
        None => {
            return Err(TokenizerError::Vocabulary {
                message: "the model holds no vocabulary".to_string(),
            });
        }
        Some(_) => {
            return Err(TokenizerError::Vocabulary {
                message: "the vocabulary is neither a list nor a map".to_string(),
            });
        }
    }

    tokens.sort_by_key(|token| token.id);
    for pair in tokens.windows(2) {
        if pair[0].id == pair[1].id {
            return Err(TokenizerError::DuplicateId { id: pair[0].id });
        }
    }

    Ok(tokens)
}

/// A float score as the nearest millionth.
///
/// A log-probability is a float, and a type carrying one cannot be `Eq` — so the tree keeps it as a
/// scaled integer: comparable, exact to a millionth, and enough precision for scores that decide a
/// segmentation. A score that is not finite keeps its sign rather than vanishing.
fn scale(score: f64) -> i64 {
    let scaled = (score * 1_000_000.0).round();
    if scaled.is_nan() {
        return 0;
    }
    if scaled >= i64::MAX as f64 {
        return i64::MAX;
    }
    if scaled <= i64::MIN as f64 {
        return i64::MIN;
    }

    scaled as i64
}

/// The merge table, which the format writes two ways.
///
/// A row is either a pair of strings or one string with a space between them. Both are read as the
/// pair they mean, and the order is kept: a byte-pair merge table is ranked, and a pair's rank is
/// its position.
fn merge_table(merges: Option<&Value>) -> Result<Vec<TokenizerMerge>, TokenizerError> {
    let Some(merges) = merges else {
        return Ok(Vec::new());
    };
    let rows = merges
        .as_array()
        .ok_or_else(|| TokenizerError::Vocabulary {
            message: "the merge table is not a list".to_string(),
        })?;

    rows.iter()
        .map(|row| match row {
            Value::Array(pair) if pair.len() == 2 => {
                let left = pair[0].as_str().ok_or_else(|| TokenizerError::Vocabulary {
                    message: "a merge's left token is not a string".to_string(),
                })?;
                let right = pair[1].as_str().ok_or_else(|| TokenizerError::Vocabulary {
                    message: "a merge's right token is not a string".to_string(),
                })?;

                Ok(TokenizerMerge {
                    left: left.to_string(),
                    right: right.to_string(),
                })
            }
            Value::String(line) => {
                // The older spelling: one space between the two tokens of the pair.
                let (left, right) =
                    line.split_once(' ')
                        .ok_or_else(|| TokenizerError::Vocabulary {
                            message: format!("the merge {line:?} is not a pair of tokens"),
                        })?;

                Ok(TokenizerMerge {
                    left: left.to_string(),
                    right: right.to_string(),
                })
            }
            _ => Err(TokenizerError::Vocabulary {
                message: "a merge is neither a pair nor a line".to_string(),
            }),
        })
        .collect()
}

/// The added tokens, which are objects with seven facts each.
fn added_tokens(tokens: Option<&Value>) -> Result<Vec<TokenizerAddedToken>, TokenizerError> {
    let Some(tokens) = tokens else {
        return Ok(Vec::new());
    };
    let entries = tokens
        .as_array()
        .ok_or_else(|| TokenizerError::Vocabulary {
            message: "the added tokens are not a list".to_string(),
        })?;

    let mut added: Vec<TokenizerAddedToken> = Vec::with_capacity(entries.len());
    for entry in entries {
        let field = |name: &str| entry.get(name);
        let id = field("id")
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok())
            .ok_or_else(|| TokenizerError::Vocabulary {
                message: "an added token has no id".to_string(),
            })?;
        let content = field("content")
            .and_then(Value::as_str)
            .ok_or_else(|| TokenizerError::Vocabulary {
                message: "an added token has no content".to_string(),
            })?
            .to_string();
        let flag = |name: &str| field(name).and_then(Value::as_bool).unwrap_or(false);

        added.push(TokenizerAddedToken {
            id,
            content,
            single_word: flag("single_word"),
            lstrip: flag("lstrip"),
            rstrip: flag("rstrip"),
            normalized: flag("normalized"),
            special: flag("special"),
        });
    }

    Ok(added)
}

/// The settings the model states beside its type, vocabulary and merges.
fn model_parameters(model: &serde_json::Map<String, Value>) -> Vec<(String, String)> {
    model
        .iter()
        .filter(|(key, _)| !matches!(key.as_str(), "type" | "vocab" | "merges"))
        .map(|(key, value)| (key.clone(), text_of(value)))
        .collect()
}

/// One named slot of the pipeline, when the document states one.
///
/// A slot that is **present** and unreadable is refused: a stage whose `type` is missing is not a
/// tokenizer without that stage, it is a document this reader cannot follow — and dropping it would
/// report a pipeline the tokenizer does not have.
fn stage(
    document: &serde_json::Map<String, Value>,
    slot: &str,
) -> Result<Option<TokenizerComponent>, TokenizerError> {
    match document.get(slot) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => component(value).map(Some),
    }
}

/// One pipeline stage, and the stages a `Sequence` holds.
fn component(value: &Value) -> Result<TokenizerComponent, TokenizerError> {
    let stage = value.as_object().ok_or_else(|| TokenizerError::Pipeline {
        message: "a stage is not an object".to_string(),
    })?;
    let name =
        stage
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| TokenizerError::Pipeline {
                message: "a stage names no type".to_string(),
            })?;
    let kind = TokenizerComponentKind::of_name(name);

    // The key a sequence's children are under is named for the stage it sits on, so all four
    // spellings are looked for rather than one — and a child that cannot be read is refused, because
    // dropping it would report a pipeline the tokenizer does not have.
    let mut children = Vec::new();
    for key in ["normalizers", "pretokenizers", "processors", "decoders"] {
        let Some(stages) = stage.get(key).and_then(Value::as_array) else {
            continue;
        };
        for child in stages {
            children.push(component(child)?);
        }
    }

    // Everything else the component was given is a parameter, kept as the document's own text
    // because which parameters a kind takes is that kind's business.
    let parameters = stage
        .iter()
        .filter(|(key, _)| {
            !matches!(
                key.as_str(),
                "type" | "normalizers" | "pretokenizers" | "processors" | "decoders"
            )
        })
        .map(|(key, value)| (key.clone(), text_of(value)))
        .collect();

    Ok(TokenizerComponent {
        kind,
        parameters,
        children,
    })
}

/// A document value as text, which is what a parameter is.
///
/// A string is its own text; anything else is written the way JSON writes it, because a parameter's
/// shape belongs to the component that takes it rather than to the pipeline that carries it.
fn text_of(value: &Value) -> String {
    value.to_string()
}

/// The reading limits the document sets, when it sets any.
fn limits(document: &serde_json::Map<String, Value>) -> TokenizerLimits {
    let truncation = document.get("truncation").and_then(Value::as_object);
    let padding = document.get("padding").and_then(Value::as_object);

    TokenizerLimits {
        // A truncation object with `"max_length": null` states that no length is set, which is why
        // the field is read as an optional number rather than as a presence.
        truncation_max_length: truncation
            .and_then(|truncation| truncation.get("max_length"))
            .and_then(Value::as_u64),
        padding_length: padding
            .and_then(|padding| padding.get("length"))
            .and_then(Value::as_u64),
        padding_pad_id: padding
            .and_then(|padding| padding.get("pad_id"))
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok()),
    }
}

impl TokenizerFile {
    /// The tokenizer as a spine tree, under a root that names the dialect.
    ///
    /// One node per vocabulary entry and per merge, as the container readers do it: the vocabulary is
    /// the model's alphabet and its ids are how the model is addressed, so a count of 128 000 along
    /// one attribute would be a summary of the fact rather than the fact.
    ///
    /// Each fact is written once. What the *model* declares — its algorithm, its vocabulary and its
    /// merge table — is on the `Model` node, and the `Tokenizer` node carries only what is about the
    /// document as a whole: the tokens added on top, the version, the reading limits.
    pub fn to_uast(&self) -> Result<Uast, TokenizerError> {
        let mut builder = TreeBuilder::new();

        let model = builder.push_leaf(
            TokenizerNode::Model.node_type(),
            Span::EMPTY,
            self.model_attributes()?,
        )?;

        let mut children = vec![model];
        for token in &self.vocab {
            children.push(push_token(&mut builder, token)?);
        }
        for merge in &self.merges {
            children.push(push_merge(&mut builder, merge)?);
        }
        for token in &self.added_tokens {
            children.push(push_added_token(&mut builder, token)?);
        }
        // The slot a stage sits in is half the fact: the same component splits text as a
        // pre-tokenizer and joins it as a decoder.
        for (role, stage) in [
            (TokenizerStageRole::Normalize, &self.normalizer),
            (TokenizerStageRole::PreTokenize, &self.pre_tokenizer),
            (TokenizerStageRole::PostProcess, &self.post_processor),
            (TokenizerStageRole::Decode, &self.decoder),
        ] {
            if let Some(stage) = stage {
                children.push(push_component(&mut builder, stage, Some(role))?);
            }
        }

        let tokenizer = builder.push(
            TokenizerNode::Tokenizer.node_type(),
            Span::EMPTY,
            self.attributes()?,
            &children,
        )?;
        // A tokenizer's configuration is not text and has no language to name, so the root's
        // `language` is left out and the dialect is the body's `(dialect, type)` pair.
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[tokenizer])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(TokenizerError::Tree)
    }

    /// The facts the model node carries, which are the ones about the vocabulary.
    fn model_attributes(&self) -> Result<Vec<(String, AttributeValue)>, TokenizerError> {
        let mut attributes = vec![
            (
                "kind".to_string(),
                AttributeValue::Text(self.model.name().to_string()),
            ),
            (
                "vocab".to_string(),
                AttributeValue::Integer(count(self.vocab.len() as u64)?),
            ),
            (
                "merges".to_string(),
                AttributeValue::Integer(count(self.merges.len() as u64)?),
            ),
            (
                "uses_merges".to_string(),
                AttributeValue::Flag(self.model.uses_merges()),
            ),
        ];
        if !self.model_parameters.is_empty() {
            attributes.push((
                "parameters".to_string(),
                AttributeValue::Text(joined(&self.model_parameters)),
            ));
        }

        Ok(attributes)
    }

    /// The facts the tokenizer node carries, which are the ones about the document.
    fn attributes(&self) -> Result<Vec<(String, AttributeValue)>, TokenizerError> {
        let mut attributes = vec![
            (
                "model".to_string(),
                AttributeValue::Text(self.model.name().to_string()),
            ),
            (
                "added_tokens".to_string(),
                AttributeValue::Integer(count(self.added_tokens.len() as u64)?),
            ),
        ];
        if let Some(version) = &self.version {
            attributes.push(("version".to_string(), AttributeValue::Text(version.clone())));
        }
        if let Some(length) = self.limits.truncation_max_length {
            attributes.push((
                "truncation_max_length".to_string(),
                AttributeValue::Integer(count(length)?),
            ));
        }
        if let Some(length) = self.limits.padding_length {
            attributes.push((
                "padding_length".to_string(),
                AttributeValue::Integer(count(length)?),
            ));
        }
        if let Some(id) = self.limits.padding_pad_id {
            attributes.push((
                "padding_pad_id".to_string(),
                AttributeValue::Integer(i64::from(id)),
            ));
        }

        Ok(attributes)
    }
}

/// One vocabulary entry as a node: the token and the id that addresses it.
fn push_token(builder: &mut TreeBuilder, token: &TokenizerToken) -> Result<NodeId, TokenizerError> {
    Ok(builder.push_leaf(
        TokenizerNode::Token.node_type(),
        Span::EMPTY,
        vec![
            (
                "id".to_string(),
                AttributeValue::Integer(i64::from(token.id)),
            ),
            ("text".to_string(), AttributeValue::Text(token.text.clone())),
        ],
    )?)
}

/// One merge as a node. Its rank is its position, which the tree says by being in order.
fn push_merge(builder: &mut TreeBuilder, merge: &TokenizerMerge) -> Result<NodeId, TokenizerError> {
    Ok(builder.push_leaf(
        TokenizerNode::Merge.node_type(),
        Span::EMPTY,
        vec![
            ("left".to_string(), AttributeValue::Text(merge.left.clone())),
            (
                "right".to_string(),
                AttributeValue::Text(merge.right.clone()),
            ),
        ],
    )?)
}

/// One added token as a node, with every flag that decides where it is recognised.
fn push_added_token(
    builder: &mut TreeBuilder,
    token: &TokenizerAddedToken,
) -> Result<NodeId, TokenizerError> {
    Ok(builder.push_leaf(
        TokenizerNode::AddedToken.node_type(),
        Span::EMPTY,
        vec![
            (
                "id".to_string(),
                AttributeValue::Integer(i64::from(token.id)),
            ),
            (
                "content".to_string(),
                AttributeValue::Text(token.content.clone()),
            ),
            (
                "single_word".to_string(),
                AttributeValue::Flag(token.single_word),
            ),
            ("lstrip".to_string(), AttributeValue::Flag(token.lstrip)),
            ("rstrip".to_string(), AttributeValue::Flag(token.rstrip)),
            (
                "normalized".to_string(),
                AttributeValue::Flag(token.normalized),
            ),
            ("special".to_string(), AttributeValue::Flag(token.special)),
        ],
    )?)
}

/// One pipeline stage as a node, with the stages a sequence holds beneath it.
fn push_component(
    builder: &mut TreeBuilder,
    stage: &TokenizerComponent,
    role: Option<TokenizerStageRole>,
) -> Result<NodeId, TokenizerError> {
    let mut attributes = vec![(
        "kind".to_string(),
        AttributeValue::Text(stage.kind.name().to_string()),
    )];
    // Only the four slots of the pipeline have a role; a stage inside a sequence is the sequence's.
    if let Some(role) = role {
        attributes.push((
            "role".to_string(),
            AttributeValue::Text(role.name().to_string()),
        ));
    }
    // A component's parameters are open data — which of them a kind takes is that kind's business —
    // so they travel as the document wrote them rather than as attributes whose names would be the
    // document's to choose.
    if !stage.parameters.is_empty() {
        attributes.push((
            "parameters".to_string(),
            AttributeValue::Text(joined(&stage.parameters)),
        ));
    }

    let mut children = Vec::with_capacity(stage.children.len());
    for child in &stage.children {
        children.push(push_component(builder, child, None)?);
    }

    Ok(builder.push(
        TokenizerNode::Component.node_type(),
        Span::EMPTY,
        attributes,
        &children,
    )?)
}

/// Text parameters as the document wrote them, in one attribute.
fn joined(parameters: &[(String, String)]) -> String {
    parameters
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<String>>()
        .join("; ")
}

/// A count as an attribute.
fn count(value: u64) -> Result<i64, TokenizerError> {
    i64::try_from(value).map_err(|_| TokenizerError::Unrepresentable(value))
}

#[cfg(test)]
mod tests {
    use super::TokenizerFile;
    use crate::{TokenizerComponentKind, TokenizerError, TokenizerModelKind};
    use uast_core::{AttributeValue, DialectId, LanguageBearing, TokenizerNode, Uast};

    /// A tokenizer document in the shape a release ships: a byte-level BPE.
    const BPE: &str = r#"{
      "version": "1.0",
      "truncation": {"direction": "Right", "max_length": 1048576},
      "padding": {"strategy": "BatchLongest", "length": null, "pad_id": 1},
      "added_tokens": [
        {"id": 0, "content": "<|begin|>", "single_word": false, "lstrip": false,
         "rstrip": false, "normalized": false, "special": true},
        {"id": 1, "content": "▁", "single_word": false, "lstrip": true,
         "rstrip": false, "normalized": false, "special": false}
      ],
      "normalizer": {"type": "Sequence", "normalizers": [
        {"type": "NFKC"},
        {"type": "Replace", "pattern": {"String": " "}, "content": "▁"}
      ]},
      "pre_tokenizer": {"type": "ByteLevel", "add_prefix_space": false, "trim_offsets": true},
      "post_processor": {"type": "ByteLevel"},
      "decoder": {"type": "ByteLevel"},
      "model": {
        "type": "BPE",
        "vocab": {"a": 0, "b": 1, "ab": 2},
        "merges": [["a", "b"], "a b"]
      }
    }"#;

    #[test]
    fn a_tokenizer_document_is_read_into_its_facts() {
        let tokenizer = TokenizerFile::parse(BPE).expect("a tokenizer");

        assert_eq!(tokenizer.model, TokenizerModelKind::Bpe);
        assert_eq!(tokenizer.version.as_deref(), Some("1.0"));

        // The vocabulary is a map here, so the ids are the values — and the list is in id order.
        assert_eq!(tokenizer.vocab.len(), 3);
        assert_eq!(tokenizer.vocab[0].id, 0);
        assert_eq!(tokenizer.vocab[0].text, "a");
        assert_eq!(
            tokenizer.token(2).map(|token| token.text.as_str()),
            Some("ab")
        );
        assert_eq!(tokenizer.id_of("b"), Some(1));
        assert_eq!(tokenizer.id_of("c"), None);

        // Both spellings of a merge are the same pair, and the order is the rank.
        assert_eq!(tokenizer.merges.len(), 2);
        assert_eq!(tokenizer.merges[0].left, "a");
        assert_eq!(tokenizer.merges[0].right, "b");
        assert_eq!(tokenizer.merges[1].joined(), "a b");

        // An added token carries the flags that decide where it is recognised.
        assert_eq!(tokenizer.added_tokens.len(), 2);
        assert!(tokenizer.added_tokens[0].special);
        assert!(tokenizer.added_tokens[1].lstrip);
        assert_eq!(tokenizer.flagged_tokens().len(), 1);

        // The pipeline is four stages, and a sequence holds the stages under it.
        let normalizer = tokenizer.normalizer.as_ref().expect("a normalizer");
        assert_eq!(normalizer.kind, TokenizerComponentKind::Sequence);
        assert_eq!(normalizer.children.len(), 2);
        assert_eq!(normalizer.children[0].kind, TokenizerComponentKind::Nfkc);
        // A parameter is the document's own JSON, so a string keeps its quotes — which is what
        // tells the string "true" from the boolean true.
        assert_eq!(
            normalizer.children[1].parameter("content"),
            Some("\"\u{2581}\"")
        );
        assert_eq!(normalizer.stages(), 3);
        assert_eq!(
            tokenizer
                .pre_tokenizer
                .as_ref()
                .expect("a pre-tokenizer")
                .parameter("trim_offsets"),
            Some("true")
        );

        // A limit is a fact the release states, and a `null` length is no length at all.
        assert_eq!(tokenizer.limits.truncation_max_length, Some(1_048_576));
        assert_eq!(tokenizer.limits.padding_length, None);
        assert_eq!(tokenizer.limits.padding_pad_id, Some(1));
    }

    #[test]
    fn a_vocabulary_written_as_a_list_takes_its_ids_from_positions() {
        // The other spelling: the id is the position, which is the fact a JSON tree would lose.
        let document = r#"{"model": {"type": "WordPiece", "vocab": ["[UNK]", "he", "llo"]}}"#;
        let tokenizer = TokenizerFile::parse(document).expect("a tokenizer");

        assert_eq!(tokenizer.model, TokenizerModelKind::WordPiece);
        assert_eq!(tokenizer.vocab.len(), 3);
        assert_eq!(tokenizer.id_of("[UNK]"), Some(0));
        assert_eq!(tokenizer.id_of("llo"), Some(2));
        assert!(tokenizer.merges.is_empty());
        assert!(!tokenizer.model.uses_merges());
        // No pipeline and no limits: a document states what it states.
        assert!(tokenizer.normalizer.is_none());
        assert!(tokenizer.limits.is_empty());
    }

    #[test]
    fn a_document_this_reader_cannot_follow_is_refused() {
        // An algorithm this reader does not know decides how every token is produced, so it is
        // refused rather than carried as a name nothing can act on.
        assert_eq!(
            TokenizerFile::parse(r#"{"model": {"type": "BPE-dropout", "vocab": {}}}"#),
            Err(TokenizerError::UnknownModel {
                name: "BPE-dropout".to_string()
            })
        );
        // A vocabulary at one id twice is a contradiction about how the model is addressed.
        assert_eq!(
            TokenizerFile::parse(r#"{"model": {"type": "BPE", "vocab": {"a": 0, "b": 0}}}"#),
            Err(TokenizerError::DuplicateId { id: 0 })
        );
        assert!(matches!(
            TokenizerFile::parse(r#"{"model": {"type": "BPE"}}"#),
            Err(TokenizerError::Vocabulary { .. })
        ));
        assert!(matches!(
            TokenizerFile::parse("not json"),
            Err(TokenizerError::Document { .. })
        ));
        // A model with an empty vocabulary is a tokenizer with no alphabet, which the format
        // allows to be written even if a model would not work.
        assert!(TokenizerFile::parse(r#"{"model": {"type": "BPE", "vocab": {}}}"#).is_ok());
    }

    #[test]
    fn a_unigram_vocabulary_carries_its_scores() {
        // A unigram model writes each piece with its log-probability, and the score is how it
        // chooses between segmentations — a reader that dropped it would report a vocabulary that
        // tokenizes differently from the one in the file.
        let document = r#"{"model": {"type": "Unigram", "vocab": [
            ["<unk>", 0.0], ["▁the", -4.60517], ["▁a", -5.0]
        ]}}"#;
        let tokenizer = TokenizerFile::parse(document).expect("a tokenizer");

        assert_eq!(tokenizer.model, TokenizerModelKind::Unigram);
        assert_eq!(tokenizer.vocab.len(), 3);
        assert_eq!(tokenizer.vocab[0].score(), Some(0.0));
        assert_eq!(tokenizer.vocab[1].text, "▁the");
        assert_eq!(tokenizer.vocab[1].score_millionths, Some(-4_605_170));
        assert_eq!(tokenizer.vocab[2].score(), Some(-5.0));
    }

    #[test]
    fn the_settings_beside_the_vocabulary_are_kept() {
        // `unk_token`, `byte_fallback` and the rest change what the tokenizer produces, and every
        // document on this machine states them.
        let document = "{\"model\": {\"type\": \"BPE\", \"vocab\": {\"a\": 0}, \"unk_token\": \"<unk>\", \
                        \"byte_fallback\": true, \"fuse_unk\": false, \"dropout\": null, \
                        \"continuing_subword_prefix\": \"##\", \"end_of_word_suffix\": \"</w>\"}}";
        let tokenizer = TokenizerFile::parse(document).expect("a tokenizer");
        let setting = |name: &str| {
            tokenizer
                .model_parameters
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };

        assert_eq!(setting("unk_token"), Some("\"<unk>\""));
        assert_eq!(setting("byte_fallback"), Some("true"));
        assert_eq!(setting("fuse_unk"), Some("false"));
        assert_eq!(setting("continuing_subword_prefix"), Some("\"##\""));
        // A setting that is stated as null is stated, and reads as null rather than as absent.
        assert_eq!(setting("dropout"), Some("null"));
        assert_eq!(setting("vocab"), None, "the vocabulary is not a setting");
    }

    #[test]
    fn a_stage_this_reader_cannot_read_is_refused_rather_than_dropped() {
        // A stage with no `type` is a document that cannot be followed, not a tokenizer without that
        // stage: dropping it would report a pipeline the tokenizer does not have.
        assert!(matches!(
            TokenizerFile::parse(r#"{"model": {"type": "BPE", "vocab": {}}, "pre_tokenizer": {}}"#),
            Err(TokenizerError::Pipeline { .. })
        ));
        // The same for a stage inside a sequence.
        assert!(matches!(
            TokenizerFile::parse(
                r#"{"model": {"type": "BPE", "vocab": {}},
                    "normalizer": {"type": "Sequence", "normalizers": [{"pattern": "x"}]}}"#
            ),
            Err(TokenizerError::Pipeline { .. })
        ));
        // A slot that is absent or null is a slot the document does not use.
        let tokenizer =
            TokenizerFile::parse(r#"{"model": {"type": "BPE", "vocab": {}}, "decoder": null}"#)
                .expect("a tokenizer");
        assert!(tokenizer.decoder.is_none());
    }

    #[test]
    fn the_tokenizer_becomes_a_tree_that_holds_every_token() {
        let tokenizer = TokenizerFile::parse(BPE).expect("a tokenizer");
        let Uast::Tree(tree) = tokenizer.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        assert_eq!(
            tree.grammar().expect("a grammar"),
            Some(DialectId::TOKENIZER)
        );
        let root = tree.body().expect("a root has one body");
        assert_eq!(
            tree.node(root).node_type,
            TokenizerNode::Tokenizer.node_type()
        );
        let attribute = |key: &str| tree.node(root).attribute(key).cloned();
        assert_eq!(
            attribute("model"),
            Some(AttributeValue::Text("BPE".to_string()))
        );
        assert_eq!(attribute("added_tokens"), Some(AttributeValue::Integer(2)));
        // The model's facts are on the model node and the document's are here — one representation
        // of each, which is why the tokenizer node carries no `vocab` of its own.
        assert_eq!(attribute("vocab"), None);
        assert_eq!(attribute("merges"), None);
        let model_node = tree.node(root).children[0];
        assert_eq!(
            tree.node(model_node).attribute("vocab"),
            Some(&AttributeValue::Integer(3))
        );
        assert_eq!(
            tree.node(model_node).attribute("merges"),
            Some(&AttributeValue::Integer(2))
        );
        assert_eq!(
            attribute("truncation_max_length"),
            Some(AttributeValue::Integer(1_048_576))
        );

        // The model, three tokens, two merges, two added tokens and four stages — the normalizer's
        // own children sit under it, so they are not counted twice.
        assert_eq!(tree.node(root).children.len(), 1 + 3 + 2 + 2 + 4);
        assert_eq!(
            tree.node(tree.node(root).children[0]).node_type,
            TokenizerNode::Model.node_type()
        );
        let token = tree.node(root).children[2];
        assert_eq!(tree.node(token).node_type, TokenizerNode::Token.node_type());
        assert_eq!(
            tree.node(token).attribute("id"),
            Some(&AttributeValue::Integer(1))
        );
        assert_eq!(
            tree.node(token).attribute("text"),
            Some(&AttributeValue::Text("b".to_string()))
        );

        // The pipeline's stages are nodes, and a sequence's stages are its children.
        let stages = &tree.node(root).children[8..];
        assert!(
            stages
                .iter()
                .all(|stage| tree.node(*stage).node_type == TokenizerNode::Component.node_type())
        );
        let normalizer = stages[0];
        assert_eq!(
            tree.node(normalizer).attribute("kind"),
            Some(&AttributeValue::Text("Sequence".to_string()))
        );
        assert_eq!(tree.node(normalizer).children.len(), 2);
        let replace = tree.node(normalizer).children[1];
        assert_eq!(
            tree.node(replace).attribute("parameters"),
            Some(&AttributeValue::Text(
                "content=\"\u{2581}\"; pattern={\"String\":\" \"}".to_string()
            ))
        );
    }

    /// The tokenizer documents on this machine: 128 000 tokens and 127 741 merges.
    #[test]
    #[ignore = "reads the checkpoints on this machine"]
    fn a_real_tokenizer_is_one_tree() {
        let Ok(text) = std::fs::read_to_string("/tank/share/models/DS41-mini/tokenizer.json")
        else {
            return;
        };
        let tokenizer = TokenizerFile::parse(&text).expect("the release's tokenizer");

        assert_eq!(tokenizer.model, TokenizerModelKind::Bpe);
        assert_eq!(tokenizer.vocab.len(), 128_000);
        assert_eq!(tokenizer.merges.len(), 127_741);
        assert_eq!(tokenizer.added_tokens.len(), 1_283);

        // The ids are the map's values, and they run from zero without a gap.
        assert_eq!(tokenizer.vocab.first().map(|token| token.id), Some(0));
        assert_eq!(tokenizer.vocab.last().map(|token| token.id), Some(127_999));
        // The id addresses the token both ways: the first is the begin-of-sentence marker.
        assert_eq!(
            tokenizer.token(0).map(|token| token.text.as_str()),
            Some("<\u{ff5c}begin\u{2581}of\u{2581}sentence\u{ff5c}>")
        );
        assert!(
            tokenizer
                .added_tokens
                .iter()
                .all(|token| token.id < 130_000)
        );
        // Most of them are special, and the flagged ones are where two tokenizers over the same
        // vocabulary could disagree about what matches.
        let special = tokenizer
            .added_tokens
            .iter()
            .filter(|token| token.special)
            .count();
        assert_eq!(special, 1_229);
        assert_eq!(tokenizer.flagged_tokens().len(), 47);
        // The added ids are not all past the vocabulary: the release widened it, so the special
        // tokens at the front are ids the vocabulary itself addresses.
        assert_eq!(tokenizer.added_tokens[0].id, 0);

        // The pre-tokenizer is a sequence, and its first stage is a pattern split — the component
        // the corpus added to the set the reader knows.
        let pre_tokenizer = tokenizer.pre_tokenizer.as_ref().expect("a pre-tokenizer");
        assert_eq!(pre_tokenizer.kind, TokenizerComponentKind::Sequence);
        assert_eq!(
            pre_tokenizer.children[0].kind,
            TokenizerComponentKind::Split
        );

        // The model's own settings are stated by every document on this machine, and dropping them
        // would report a tokenizer that produces different tokens from the one in the file. Here the
        // release states them as `false` and `null` — which are answers, not absences.
        let setting = |name: &str| {
            tokenizer
                .model_parameters
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(setting("byte_fallback"), Some("false"));
        assert_eq!(setting("fuse_unk"), Some("false"));
        assert_eq!(setting("unk_token"), Some("null"));
        assert_eq!(tokenizer.model_parameters.len(), 6);

        let Uast::Tree(tree) = tokenizer.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };
        let root = tree.body().expect("a root has one body");
        // The vocabulary's facts are on the model node, which is where they are stated.
        let model = tree.node(root).children[0];
        assert_eq!(
            tree.node(model).attribute("vocab"),
            Some(&AttributeValue::Integer(128_000))
        );
        // One node per token and per merge, so the tree holds the vocabulary rather than a count
        // of it.
        assert!(
            tree.node(root).children.len() >= 128_000 + 127_741,
            "{}",
            tree.node(root).children.len()
        );
    }
}
