//! A checkpoint written as several files, joined by the index that names them.

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeType, SafetensorsNode, Span, TreeBuilder, Uast};

use crate::safetensors_set_document::SafetensorsSetDocument;
use crate::{SafetensorsError, SafetensorsIndex, SafetensorsShard, SafetensorsTensor};

/// A checkpoint that is several files and the index that says which holds what.
///
/// A release too large for one file is written as numbered shards, and each shard declares only
/// its own tensors — so a shard is a *slice* of a checkpoint rather than a checkpoint. What makes
/// the slices one model is `model.safetensors.index.json`: the same tensor names again, each
/// pointing at a file. That makes the join a **check** rather than an assumption, because both
/// sides state the same facts and the reader can say whether they agree.
///
/// The shards are kept in the order they were given, because a shard's name already says where it
/// sits (`model-00007-of-00035`) and inventing an order would be deciding something the release
/// has already decided.
///
/// The invariants are the constructor's, so a set that came out of a serde document goes through
/// them again — a hand-edited file cannot arrive as a set the constructor would have refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SafetensorsSetDocument", into = "SafetensorsSetDocument")]
pub struct SafetensorsSet {
    shards: Vec<SafetensorsShard>,
    index: Option<SafetensorsIndex>,
}

impl TryFrom<SafetensorsSetDocument> for SafetensorsSet {
    type Error = SafetensorsError;

    fn try_from(document: SafetensorsSetDocument) -> Result<Self, Self::Error> {
        Self::new(document.shards, document.index)
    }
}

impl From<SafetensorsSet> for SafetensorsSetDocument {
    fn from(set: SafetensorsSet) -> Self {
        Self {
            shards: set.shards,
            index: set.index,
        }
    }
}

impl SafetensorsSet {
    /// The set the shards and index make, refusing a join that does not hold.
    ///
    /// With an index, every name it maps must be a tensor of the shard it names, and every shard
    /// it names must be one of the shards given. Tensors a shard declares and the index does not
    /// name are **reported** rather than refused: an index that omits a tensor is an incomplete
    /// index, which is a fact about the release rather than a reason not to read it.
    pub fn new(
        shards: Vec<SafetensorsShard>,
        index: Option<SafetensorsIndex>,
    ) -> Result<Self, SafetensorsError> {
        if shards.is_empty() {
            return Err(SafetensorsError::EmptySet);
        }

        let mut names: Vec<&str> = Vec::new();
        for shard in &shards {
            if names.contains(&shard.name.as_str()) {
                return Err(SafetensorsError::DuplicateShard {
                    name: shard.name.clone(),
                });
            }
            names.push(&shard.name);
        }

        // A tensor's name is how a checkpoint is addressed, so two shards answering to one name
        // would make the set's answer depend on which shard it looked in first.
        let mut tensors: Vec<&str> = Vec::new();
        for shard in &shards {
            for tensor in &shard.file.tensors {
                if tensors.contains(&tensor.name.as_str()) {
                    return Err(SafetensorsError::DuplicateTensor {
                        name: tensor.name.clone(),
                    });
                }
                tensors.push(&tensor.name);
            }
        }

        if let Some(index) = &index {
            for (name, shard_name) in &index.weight_map {
                let Some(shard) = shards.iter().find(|shard| &shard.name == shard_name) else {
                    return Err(SafetensorsError::MissingShard {
                        name: name.clone(),
                        shard: shard_name.clone(),
                    });
                };
                if shard.file.tensor(name).is_none() {
                    return Err(SafetensorsError::TensorNotInShard {
                        name: name.clone(),
                        shard: shard_name.clone(),
                    });
                }
            }
        }

        Ok(Self { shards, index })
    }

    /// The shards, in the order they were given.
    pub fn shards(&self) -> &[SafetensorsShard] {
        &self.shards
    }

    /// The index, when the checkpoint was released with one.
    pub fn index(&self) -> Option<&SafetensorsIndex> {
        self.index.as_ref()
    }

    /// How many files the checkpoint is written as.
    pub fn len(&self) -> usize {
        self.shards.len()
    }

    /// Whether the set holds no shard, which a checkpoint never does.
    pub fn is_empty(&self) -> bool {
        self.shards.is_empty()
    }

    /// The tensor declared under `name`, wherever in the release it lives.
    pub fn tensor(&self, name: &str) -> Option<&SafetensorsTensor> {
        self.shards.iter().find_map(|shard| shard.file.tensor(name))
    }

    /// The shard that declares `name`.
    pub fn shard_of(&self, name: &str) -> Option<&str> {
        self.shards
            .iter()
            .find(|shard| shard.file.tensor(name).is_some())
            .map(|shard| shard.name.as_str())
    }

    /// How many tensors the shards declare between them.
    pub fn tensor_count(&self) -> usize {
        self.shards
            .iter()
            .map(|shard| shard.file.tensors.len())
            .sum()
    }

    /// The tensors the shards declare that the index does not name.
    ///
    /// Empty when there is no index, because then nothing has been claimed about them.
    pub fn unindexed(&self) -> Vec<&str> {
        let Some(index) = &self.index else {
            return Vec::new();
        };

        self.shards
            .iter()
            .flat_map(|shard| shard.file.tensors.iter())
            .filter(|tensor| index.shard_of(&tensor.name).is_none())
            .map(|tensor| tensor.name.as_str())
            .collect()
    }

    /// The shards whose tensors the index never mentions.
    ///
    /// A shard the index names at all is a shard the release expects; one whose tensors it never
    /// mentions is a file that arrived without its map.
    pub fn shards_without_indexed_tensors(&self) -> Vec<&str> {
        let Some(index) = &self.index else {
            return Vec::new();
        };

        self.shards
            .iter()
            .filter(|shard| {
                shard
                    .file
                    .tensors
                    .iter()
                    .all(|tensor| index.shard_of(&tensor.name) != Some(shard.name.as_str()))
            })
            .map(|shard| shard.name.as_str())
            .collect()
    }

    /// The bytes the shards' tensors occupy between them.
    ///
    /// A tensor's extent is what it covers in the payload, so the sum over the release is the
    /// number an index's `total_size` is declaring.
    pub fn tensor_bytes(&self) -> u64 {
        self.shards
            .iter()
            .flat_map(|shard| shard.file.tensors.iter())
            .map(|tensor| tensor.end.saturating_sub(tensor.begin))
            .sum()
    }

    /// Whether the index's declared size is the size the shards hold.
    ///
    /// `None` when no index declares a size, because then nothing has been claimed. This is the
    /// third claim-and-verdict pair the format offers: the index states a byte total, the shards
    /// state their extents, and the two either agree or they do not.
    pub fn indexed_bytes_ok(&self) -> Option<bool> {
        let declared = self.index.as_ref().and_then(|index| index.total_bytes)?;

        Some(declared == self.tensor_bytes())
    }

    /// The set as a spine tree: one checkpoint node per shard, under one set node.
    pub fn to_uast(&self) -> Result<Uast, SafetensorsError> {
        let mut builder = TreeBuilder::new();
        let mut children = Vec::with_capacity(self.shards.len());
        for shard in &self.shards {
            children.push(
                shard
                    .file
                    .push_checkpoint(&mut builder, Some(&shard.name))?,
            );
        }

        let mut attributes = vec![
            (
                "shards".to_string(),
                AttributeValue::Integer(count(self.shards.len() as u64)?),
            ),
            (
                "tensors".to_string(),
                AttributeValue::Integer(count(self.tensor_count() as u64)?),
            ),
        ];
        // The index is the release's own statement, so what it names and what it leaves unnamed
        // are kept apart rather than summed into one number.
        if let Some(index) = &self.index {
            attributes.push((
                "indexed".to_string(),
                AttributeValue::Integer(count(index.len() as u64)?),
            ));
            attributes.push((
                "unindexed".to_string(),
                AttributeValue::Integer(count(self.unindexed().len() as u64)?),
            ));
            if let Some(total) = index.total_bytes {
                attributes.push((
                    "indexed_bytes".to_string(),
                    AttributeValue::Integer(count(total)?),
                ));
                // The index states a total and the shards state their extents, so the tree says
                // whether the two agree rather than leaving the reader to add up 50 000 tensors.
                attributes.push((
                    "bytes_agree".to_string(),
                    AttributeValue::Flag(self.indexed_bytes_ok().unwrap_or(false)),
                ));
            }
        }

        let set = builder.push(
            SafetensorsNode::Set.node_type(),
            Span::EMPTY,
            attributes,
            &children,
        )?;
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[set])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(SafetensorsError::Tree)
    }
}

/// A count as an attribute.
fn count(value: u64) -> Result<i64, SafetensorsError> {
    i64::try_from(value).map_err(|_| SafetensorsError::Unrepresentable(value))
}

#[cfg(test)]
mod tests {
    use super::SafetensorsSet;
    use crate::{
        SafetensorsDtype, SafetensorsError, SafetensorsFile, SafetensorsIndex, SafetensorsShard,
        SafetensorsTensor,
    };
    use uast_core::{AttributeValue, DialectId, LanguageBearing, SafetensorsNode, Uast};

    /// A shard holding the given tensors, one per name, at 16-byte ranges.
    fn shard(name: &str, tensors: &[&str]) -> SafetensorsShard {
        SafetensorsShard {
            name: name.to_string(),
            file: SafetensorsFile {
                header_bytes: 128,
                data_offset: 136,
                metadata: Vec::new(),
                tensors: tensors
                    .iter()
                    .enumerate()
                    .map(|(index, tensor)| SafetensorsTensor {
                        name: tensor.to_string(),
                        dtype: SafetensorsDtype::F32,
                        shape: vec![4],
                        begin: index as u64 * 16,
                        end: index as u64 * 16 + 16,
                    })
                    .collect(),
            },
        }
    }

    /// The index naming each `(tensor, shard)` pair.
    fn index(pairs: &[(&str, &str)]) -> SafetensorsIndex {
        SafetensorsIndex {
            total_bytes: Some(267_511_478_360),
            weight_map: pairs
                .iter()
                .map(|(tensor, shard)| (tensor.to_string(), shard.to_string()))
                .collect(),
        }
    }

    #[test]
    fn a_release_of_several_shards_is_one_checkpoint() {
        let set = SafetensorsSet::new(
            vec![
                shard("model-00001-of-00002.safetensors", &["a.w", "b.w"]),
                shard("model-00002-of-00002.safetensors", &["c.w"]),
            ],
            Some(index(&[
                ("a.w", "model-00001-of-00002.safetensors"),
                ("b.w", "model-00001-of-00002.safetensors"),
                ("c.w", "model-00002-of-00002.safetensors"),
            ])),
        )
        .expect("a complete release");

        assert_eq!(set.len(), 2);
        assert!(!set.is_empty());
        assert_eq!(set.tensor_count(), 3);
        // The index and the shards agree, so nothing is left unnamed.
        assert!(set.unindexed().is_empty());
        assert!(set.shards_without_indexed_tensors().is_empty());

        // A tensor's shard is answered by the set, and by the tree's structure.
        assert_eq!(
            set.shard_of("a.w"),
            Some("model-00001-of-00002.safetensors")
        );
        assert_eq!(
            set.shard_of("c.w"),
            Some("model-00002-of-00002.safetensors")
        );
        assert_eq!(set.shard_of("d.w"), None);
        assert!(set.tensor("b.w").is_some());
    }

    #[test]
    fn the_set_tree_holds_one_checkpoint_per_shard() {
        let set = SafetensorsSet::new(
            vec![
                shard("model-00001-of-00002.safetensors", &["a.w"]),
                shard("model-00002-of-00002.safetensors", &["b.w"]),
            ],
            Some(index(&[
                ("a.w", "model-00001-of-00002.safetensors"),
                ("b.w", "model-00002-of-00002.safetensors"),
            ])),
        )
        .expect("a complete release");
        let Uast::Tree(tree) = set.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        assert_eq!(
            tree.grammar().expect("a grammar"),
            Some(DialectId::SAFETENSORS)
        );
        let set_node = tree.body().expect("a root has one body");
        assert_eq!(
            tree.node(set_node).node_type,
            SafetensorsNode::Set.node_type()
        );
        let attribute = |key: &str| tree.node(set_node).attribute(key).cloned();
        assert_eq!(attribute("shards"), Some(AttributeValue::Integer(2)));
        assert_eq!(attribute("tensors"), Some(AttributeValue::Integer(2)));
        assert_eq!(attribute("indexed"), Some(AttributeValue::Integer(2)));
        assert_eq!(attribute("unindexed"), Some(AttributeValue::Integer(0)));
        assert_eq!(
            attribute("indexed_bytes"),
            Some(AttributeValue::Integer(267_511_478_360))
        );

        // Each shard is a checkpoint node naming the file it came from, and its tensors are
        // inside it — so a tensor's shard is the node it sits under.
        assert_eq!(tree.node(set_node).children.len(), 2);
        let first = tree.node(set_node).children[0];
        assert_eq!(
            tree.node(first).node_type,
            SafetensorsNode::Checkpoint.node_type()
        );
        assert_eq!(
            tree.node(first).attribute("shard"),
            Some(&AttributeValue::Text(
                "model-00001-of-00002.safetensors".to_string()
            ))
        );
        let tensors = tree
            .node(first)
            .children
            .iter()
            .filter(|child| tree.node(**child).node_type == SafetensorsNode::Tensor.node_type())
            .count();
        assert_eq!(tensors, 1);
    }

    #[test]
    fn an_index_that_names_a_shard_the_set_does_not_hold_is_refused() {
        // The index is the release's map, so a shard it names and the set lacks is a release that
        // is missing a file rather than one that needs no file.
        assert_eq!(
            SafetensorsSet::new(
                vec![shard("model-00001-of-00002.safetensors", &["a.w"])],
                Some(index(&[("b.w", "model-00002-of-00002.safetensors")])),
            ),
            Err(SafetensorsError::MissingShard {
                name: "b.w".to_string(),
                shard: "model-00002-of-00002.safetensors".to_string()
            })
        );
    }

    #[test]
    fn an_index_that_puts_a_tensor_in_the_wrong_shard_is_refused() {
        // The index and the shard both state where a tensor is, so a disagreement is reported
        // rather than resolved in favour of one of them.
        assert_eq!(
            SafetensorsSet::new(
                vec![
                    shard("model-00001-of-00002.safetensors", &["a.w"]),
                    shard("model-00002-of-00002.safetensors", &["b.w"]),
                ],
                Some(index(&[("a.w", "model-00002-of-00002.safetensors")])),
            ),
            Err(SafetensorsError::TensorNotInShard {
                name: "a.w".to_string(),
                shard: "model-00002-of-00002.safetensors".to_string()
            })
        );
    }

    #[test]
    fn a_tensor_the_index_never_names_is_reported() {
        // An incomplete index is a fact about the release, not a reason to refuse it: what the
        // shards hold and the index does not name is reported.
        let set = SafetensorsSet::new(
            vec![
                shard("model-00001-of-00002.safetensors", &["a.w"]),
                shard("model-00002-of-00002.safetensors", &["b.w"]),
            ],
            Some(index(&[("a.w", "model-00001-of-00002.safetensors")])),
        )
        .expect("a release the index describes in part");

        assert_eq!(set.unindexed(), vec!["b.w"]);
        assert_eq!(
            set.shards_without_indexed_tensors(),
            vec!["model-00002-of-00002.safetensors"]
        );
        let Uast::Tree(tree) = set.to_uast().expect("a tree") else {
            panic!("a spine tree");
        };
        let set_node = tree.body().expect("a body");
        assert_eq!(
            tree.node(set_node).attribute("unindexed"),
            Some(&AttributeValue::Integer(1))
        );
    }

    #[test]
    fn a_set_that_disagrees_with_itself_is_refused() {
        assert_eq!(
            SafetensorsSet::new(Vec::new(), None),
            Err(SafetensorsError::EmptySet)
        );

        assert_eq!(
            SafetensorsSet::new(
                vec![
                    shard("model-00001-of-00002.safetensors", &["a.w"]),
                    shard("model-00001-of-00002.safetensors", &["b.w"]),
                ],
                None,
            ),
            Err(SafetensorsError::DuplicateShard {
                name: "model-00001-of-00002.safetensors".to_string()
            })
        );

        assert_eq!(
            SafetensorsSet::new(
                vec![
                    shard("model-00001-of-00002.safetensors", &["a.w"]),
                    shard("model-00002-of-00002.safetensors", &["a.w"]),
                ],
                None,
            ),
            Err(SafetensorsError::DuplicateTensor {
                name: "a.w".to_string()
            })
        );
    }

    #[test]
    fn several_shards_without_an_index_are_identified_by_their_names() {
        // A release that ships no index still says what it is: each shard declares its own
        // tensors, and the shard names are what the files are addressed by. Nothing is claimed
        // about them as a map, so nothing is reported as missing from one.
        let set = SafetensorsSet::new(
            vec![
                shard("model-00001-of-00002.safetensors", &["a.w"]),
                shard("model-00002-of-00002.safetensors", &["b.w"]),
            ],
            None,
        )
        .expect("a release without a map");

        assert_eq!(set.len(), 2);
        assert!(set.index().is_none());
        assert_eq!(set.tensor_count(), 2);
        // The shards themselves answer where a tensor is, which is what the names are for.
        assert_eq!(
            set.shard_of("a.w"),
            Some("model-00001-of-00002.safetensors")
        );
        assert_eq!(
            set.shard_of("b.w"),
            Some("model-00002-of-00002.safetensors")
        );
        // Nothing is unindexed, because nothing has been indexed.
        assert!(set.unindexed().is_empty());
        assert_eq!(set.indexed_bytes_ok(), None);
    }

    #[test]
    fn the_index_size_is_checked_against_the_tensors() {
        // The index states a byte total and the tensors state their extents, so the two either
        // agree or they do not — and a release that disagrees is described rather than refused.
        let shards = || {
            vec![
                shard("model-00001-of-00002.safetensors", &["a.w", "b.w"]),
                shard("model-00002-of-00002.safetensors", &["c.w"]),
            ]
        };
        let pairs = [
            ("a.w", "model-00001-of-00002.safetensors"),
            ("b.w", "model-00001-of-00002.safetensors"),
            ("c.w", "model-00002-of-00002.safetensors"),
        ];

        // Three tensors of sixteen bytes: the declared total holds.
        let mut honest = index(&pairs);
        honest.total_bytes = Some(48);
        let set = SafetensorsSet::new(shards(), Some(honest)).expect("a release");
        assert_eq!(set.tensor_bytes(), 48);
        assert_eq!(set.indexed_bytes_ok(), Some(true));

        // A total that does not add up is kept with its verdict, not used to refuse the release.
        let mut wrong = index(&pairs);
        wrong.total_bytes = Some(64);
        let set = SafetensorsSet::new(shards(), Some(wrong)).expect("a release");
        assert_eq!(set.indexed_bytes_ok(), Some(false));
        let Uast::Tree(tree) = set.to_uast().expect("a tree") else {
            panic!("a spine tree");
        };
        let set_node = tree.body().expect("a body");
        assert_eq!(
            tree.node(set_node).attribute("bytes_agree"),
            Some(&AttributeValue::Flag(false))
        );
    }

    #[test]
    fn a_deserialized_set_is_validated_again() {
        // The invariants are the constructor's, so a document written from a good set reads back
        // and one edited into a bad set does not.
        let set = SafetensorsSet::new(
            vec![shard("model-00001-of-00002.safetensors", &["a.w"])],
            Some(index(&[("a.w", "model-00001-of-00002.safetensors")])),
        )
        .expect("a complete release");
        let written = serde_json::to_string(&set).expect("the set to serialize");
        assert_eq!(
            serde_json::from_str::<SafetensorsSet>(&written).expect("the set to read back"),
            set
        );

        // The same document with the index pointing at a shard that is not there.
        let mut broken = set.clone();
        broken.index = Some(index(&[("a.w", "model-00002-of-00002.safetensors")]));
        let written = serde_json::to_string(&broken).expect("the set to serialize");
        assert!(serde_json::from_str::<SafetensorsSet>(&written).is_err());
    }

    #[test]
    fn a_release_without_an_index_is_still_a_checkpoint() {
        // A single-file release has no index and needs none, so the join is optional rather than
        // required — and nothing is claimed about what is unnamed.
        let set = SafetensorsSet::new(vec![shard("model.safetensors", &["a.w", "b.w"])], None)
            .expect("an unsharded release");

        assert_eq!(set.len(), 1);
        assert!(set.index().is_none());
        assert_eq!(set.tensor_count(), 2);
        assert!(set.unindexed().is_empty());
        assert!(set.shards_without_indexed_tensors().is_empty());

        let Uast::Tree(tree) = set.to_uast().expect("a tree") else {
            panic!("a spine tree");
        };
        let set_node = tree.body().expect("a body");
        // No index means no indexed count, rather than a zero that would read as one.
        assert_eq!(tree.node(set_node).attribute("indexed"), None);
    }

    /// The sharded checkpoints on this machine: 35 and 48 files, each with an index.
    #[test]
    #[ignore = "reads the checkpoints on this machine"]
    fn a_real_35_shard_release_is_one_tree() {
        use crate::SafetensorsParser;
        use std::path::Path;

        for directory in [
            "/tank/share/models/DS41-mini",
            "/tank/share/models/DeepSeek-V4.1-Flash-REAP-272E",
        ] {
            let directory = Path::new(directory);
            let Ok(text) = std::fs::read_to_string(directory.join("model.safetensors.index.json"))
            else {
                continue;
            };
            let index = SafetensorsIndex::parse(&text).expect("the release's index");

            // Every shard the index names, read in the order the index names them.
            let mut shards = Vec::new();
            for name in index.shards() {
                let Ok(handle) = std::fs::File::open(directory.join(name)) else {
                    continue;
                };
                shards.push(SafetensorsShard {
                    name: name.to_string(),
                    file: SafetensorsParser::read(handle).expect("a shard"),
                });
            }
            if shards.len() != index.shards().len() {
                continue;
            }

            let set = SafetensorsSet::new(shards, Some(index.clone())).expect("one release");

            // The index is complete: every tensor it names is in the shard it names, and no shard
            // holds a tensor the index does not.
            assert_eq!(set.len(), index.shards().len(), "{directory:?}");
            assert_eq!(set.tensor_count(), index.len(), "{directory:?}");
            assert!(set.unindexed().is_empty(), "{directory:?}");
            assert!(
                set.shards_without_indexed_tensors().is_empty(),
                "{directory:?}"
            );

            // A tensor's shard is the one the index puts it in — the join is checked, not assumed.
            let (name, shard) = index.weight_map.first().expect("an index of something");
            assert_eq!(set.shard_of(name), Some(shard.as_str()), "{directory:?}");

            // And the size the index declares is the size the tensors cover: 267 511 478 360
            // bytes of DS41-mini, added up from 50 005 extents.
            assert_eq!(
                set.indexed_bytes_ok(),
                Some(true),
                "{directory:?}: {} declared against {} held",
                index.total_bytes.unwrap_or_default(),
                set.tensor_bytes()
            );

            let Uast::Tree(tree) = set.to_uast().expect("the tree assembles") else {
                panic!("expected a spine tree");
            };
            let set_node = tree.body().expect("a root has one body");
            assert_eq!(
                tree.node(set_node).attribute("shards"),
                Some(&AttributeValue::Integer(set.len() as i64)),
                "{directory:?}"
            );
            assert_eq!(
                tree.node(set_node).children.len(),
                set.len(),
                "{directory:?}"
            );
        }
    }
}
