//! A checkpoint that may be written as several files.

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, GgufNode, NodeType, Span, TreeBuilder, Uast};

use crate::{GgufError, GgufFile, GgufSplit, GgufTensor, GgufValue, GgufWellKnownKey};

/// The files one checkpoint is written as, in the order they declare.
///
/// A large container is split into numbered files and each file's tensor table
/// holds that file's tensors, so one file is a *slice* of a checkpoint rather
/// than a checkpoint. A set is the checkpoint: one tree whose set node holds a
/// model node per file, so a tensor's shard is the model it sits under and no
/// reference to the shard is needed.
///
/// The invariants are the constructor's, so a set that came out of a serde
/// document goes through them again: a deserialized set is validated exactly as a
/// read one is, rather than being trusted because it was once written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<GgufFile>", into = "Vec<GgufFile>")]
pub struct GgufSet {
    files: Vec<GgufFile>,
}

impl TryFrom<Vec<GgufFile>> for GgufSet {
    type Error = GgufError;

    fn try_from(files: Vec<GgufFile>) -> Result<Self, Self::Error> {
        Self::new(files)
    }
}

impl From<GgufSet> for Vec<GgufFile> {
    fn from(set: GgufSet) -> Self {
        set.files
    }
}

impl GgufSet {
    /// The metadata keys the format gives to one file rather than to the checkpoint.
    ///
    /// `split.no` says which part *this* file is, so two files answering it differently is
    /// the point rather than a disagreement.
    const PER_FILE_KEYS: [GgufWellKnownKey; 1] = [GgufWellKnownKey::SplitNumber];

    /// The set the given files make, refusing a sequence that does not tile the
    /// checkpoint it declares.
    ///
    /// A set must be complete — the numbers supplied must be exactly the range from
    /// zero to the declared count minus one, so a file numbered outside that range is
    /// as much a defect as a missing one — and every file must declare the same count.
    /// The tensor names must be unique across the set, because a name is how a tensor
    /// is asked for and two files answering to one name cannot both be meant.
    ///
    /// The files are held in the order the checkpoint declares, which need not be the
    /// order they were given in. That order is established **before** anything is
    /// validated about their contents, so which file a claim is read from cannot
    /// depend on how the caller happened to sort its input.
    pub fn new(mut files: Vec<GgufFile>) -> Result<Self, GgufError> {
        if files.is_empty() {
            return Err(GgufError::EmptySet);
        }

        // The numbers first, so that every later check reads the files in the
        // checkpoint's own order.
        let declared: Vec<GgufSplit> = files.iter().filter_map(GgufFile::split).collect();

        // One checkpoint: either every file says which part it is, or there is a
        // single file and no split was declared at all.
        if declared.is_empty() {
            if files.len() > 1 {
                return Err(GgufError::UnsplitSet { files: files.len() });
            }
            return Ok(Self { files });
        }
        if declared.len() != files.len() {
            return Err(GgufError::UnsplitSet { files: files.len() });
        }

        let count = declared[0].count;
        if let Some(other) = declared.iter().find(|split| split.count != count) {
            return Err(GgufError::ConflictingSplit {
                first: count,
                second: other.count,
            });
        }

        let mut numbers: Vec<u32> = declared.iter().map(|split| split.number).collect();
        numbers.sort_unstable();
        for pair in numbers.windows(2) {
            if pair[0] == pair[1] {
                return Err(GgufError::DuplicateSplit { number: pair[0] });
            }
        }
        // A number at or past the declared count is not part of this checkpoint, and a
        // set that kept it would hold a file the checkpoint does not have.
        if let Some(number) = numbers.iter().find(|number| **number >= count) {
            return Err(GgufError::ExtraSplit {
                number: *number,
                count,
            });
        }
        let missing: Vec<u32> = (0..count)
            .filter(|number| !numbers.contains(number))
            .collect();
        if !missing.is_empty() {
            return Err(GgufError::IncompleteSplit { missing });
        }

        files.sort_by_key(|file| file.split().map_or(0, |split| split.number));

        // The tensor count over the sequence, when it is declared, is a claim about the
        // set rather than about one file — so every file that declares one has to
        // declare the same one, and the files are in the checkpoint's order by now.
        let declared_tensors: Vec<u32> =
            declared.iter().filter_map(|split| split.tensors).collect();
        if let Some(other) = declared_tensors
            .iter()
            .find(|declared| **declared != declared_tensors[0])
        {
            return Err(GgufError::ConflictingTensorCount {
                first: declared_tensors[0],
                second: *other,
            });
        }
        if let Some(declared_tensors) = declared_tensors.first() {
            let counted = files.iter().map(|file| file.tensors.len()).sum::<usize>() as u64;
            if counted != u64::from(*declared_tensors) {
                return Err(GgufError::TensorCountMismatch {
                    declared: *declared_tensors,
                    counted,
                });
            }
        }

        // A tensor's name is how the set answers for it, so two files answering to one
        // name would make `tensor` and `file_of` return whichever came first.
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for file in &files {
            for tensor in &file.tensors {
                if !seen.insert(tensor.name.as_str()) {
                    return Err(GgufError::DuplicateTensor {
                        name: tensor.name.clone(),
                    });
                }
            }
        }

        Ok(Self { files })
    }

    /// The files of the set, in the order the checkpoint declares.
    pub fn files(&self) -> &[GgufFile] {
        &self.files
    }

    /// How many files the checkpoint is written as.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether the set holds no file, which a checkpoint never does.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The tensor declared under `name`, wherever in the sequence it lives.
    pub fn tensor(&self, name: &str) -> Option<&GgufTensor> {
        self.files.iter().find_map(|file| file.tensor(name))
    }

    /// The number of the file that declares `name`, when the set holds it.
    pub fn file_of(&self, name: &str) -> Option<u32> {
        self.files
            .iter()
            .position(|file| file.tensor(name).is_some())
            .map(|index| index as u32)
    }

    /// The value recorded under `key` in the first file that holds it.
    ///
    /// A split checkpoint repeats its metadata in every file, and the set keeps
    /// one copy of each fact: the first file that declares a key answers for the
    /// set. When the files answer one key differently that first answer is still
    /// what this returns — and [`GgufSet::disagreements`] is how the set says so,
    /// because picking one of two answers silently would be recording a choice as if
    /// there had been nothing to choose.
    pub fn metadata_value(&self, key: &str) -> Option<&GgufValue> {
        self.files.iter().find_map(|file| file.metadata_value(key))
    }

    /// The metadata keys the files of the set answer differently.
    ///
    /// Every file of a split checkpoint repeats the metadata of the whole checkpoint, so
    /// two files answering one key differently is a disagreement about the checkpoint
    /// rather than about either file. The keys the format gives to a *single* file are
    /// therefore not disagreements at all: `split.no` says which file this is, and two
    /// files are supposed to answer it differently.
    pub fn disagreements(&self) -> Vec<&str> {
        let mut keys: Vec<&str> = Vec::new();
        for file in &self.files {
            for (key, _) in &file.metadata {
                if GgufWellKnownKey::from_key(key)
                    .is_some_and(|known| Self::PER_FILE_KEYS.contains(&known))
                    || keys.contains(&key.as_str())
                {
                    continue;
                }
                keys.push(key);
            }
        }

        keys.into_iter()
            .filter(|key| {
                let mut values = self
                    .files
                    .iter()
                    .filter_map(|file| file.metadata_value(key));
                let Some(first) = values.next() else {
                    return false;
                };

                values.any(|value| value != first)
            })
            .collect()
    }

    /// How many tensors the sequence declares.
    pub fn tensor_count(&self) -> usize {
        self.files.iter().map(|file| file.tensors.len()).sum()
    }

    /// The set as a spine tree: one model node per file, under one set node.
    pub fn to_uast(&self) -> Result<Uast, GgufError> {
        let mut builder = TreeBuilder::new();
        let mut models = Vec::with_capacity(self.files.len());
        for file in &self.files {
            models.push(file.push_model(&mut builder)?);
        }

        let set = builder.push(
            GgufNode::Set.node_type(),
            Span::EMPTY,
            vec![
                (
                    "files".to_string(),
                    AttributeValue::Integer(count(self.files.len())?),
                ),
                (
                    "tensors".to_string(),
                    AttributeValue::Integer(count(self.tensor_count())?),
                ),
                (
                    // A checkpoint's files repeat its metadata, so a key they answer
                    // differently is a fact about the checkpoint, not about a file.
                    "disagreements".to_string(),
                    AttributeValue::Integer(count(self.disagreements().len())?),
                ),
            ],
            &models,
        )?;
        let root: uast_core::NodeId =
            builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[set])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(GgufError::Tree)
    }
}

/// A count as an attribute.
fn count(value: usize) -> Result<i64, GgufError> {
    i64::try_from(value).map_err(|_| GgufError::Unrepresentable(value as u64))
}

#[cfg(test)]
mod tests {
    use super::GgufSet;
    use crate::{GgufError, GgufFile, GgufTensor, GgufTensorType, GgufValue};
    use uast_core::{AttributeValue, DialectId, GgufNode, LanguageBearing, Uast};

    /// A file of `count` parts, of which this is `number`.
    fn shard(number: u32, count: u32, tensors: &[&str], split_tensors: Option<u32>) -> GgufFile {
        let mut metadata = vec![
            ("split.no".to_string(), GgufValue::Uint32(number)),
            ("split.count".to_string(), GgufValue::Uint32(count)),
        ];
        if let Some(declared) = split_tensors {
            metadata.push((
                "split.tensors.count".to_string(),
                GgufValue::Uint32(declared),
            ));
        }

        GgufFile {
            version: 3,
            metadata,
            tensors: tensors
                .iter()
                .enumerate()
                .map(|(index, name)| GgufTensor {
                    name: name.to_string(),
                    shape: vec![4],
                    value_type: GgufTensorType::F32,
                    offset: index as u64 * 16,
                })
                .collect(),
            alignment: 32,
            data_offset: 1024,
        }
    }

    #[test]
    fn a_sequence_of_files_is_one_checkpoint() {
        let set = GgufSet::new(vec![
            shard(1, 2, &["b.w"], Some(2)),
            shard(0, 2, &["a.w"], Some(2)),
        ])
        .expect("a complete set");

        // The files are held in the order the checkpoint declares, whatever order
        // they arrived in.
        let numbers: Vec<u32> = set
            .files()
            .iter()
            .filter_map(|file| file.split().map(|split| split.number))
            .collect();
        assert_eq!(numbers, vec![0, 1]);
        assert_eq!(set.len(), 2);
        assert_eq!(set.tensor_count(), 2);

        // A tensor's shard is answered by the set, and by the tree's structure.
        assert_eq!(set.file_of("a.w"), Some(0));
        assert_eq!(set.file_of("b.w"), Some(1));
        assert!(set.tensor("a.w").is_some());
        assert!(set.tensor("c.w").is_none());
    }

    #[test]
    fn the_set_tree_holds_one_model_per_file() {
        let set = GgufSet::new(vec![
            shard(0, 2, &["a.w"], Some(2)),
            shard(1, 2, &["b.w"], Some(2)),
        ])
        .expect("a complete set");
        let Uast::Tree(tree) = set.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        // The dialect is the body's, as for a single file.
        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::GGUF));

        let set_node = tree.body().expect("a root has one body");
        assert_eq!(tree.node(set_node).node_type, GgufNode::Set.node_type());
        let attribute = |key: &str| tree.node(set_node).attribute(key).cloned();
        assert_eq!(attribute("files"), Some(AttributeValue::Integer(2)));
        assert_eq!(attribute("tensors"), Some(AttributeValue::Integer(2)));

        // Each file is a model node, and its tensors are inside it.
        assert_eq!(tree.node(set_node).children.len(), 2);
        for number in 0..2 {
            let model = tree.node(set_node).children[number];
            assert_eq!(tree.node(model).node_type, GgufNode::Model.node_type());
            assert_eq!(
                tree.node(model).attribute("split_number"),
                Some(&AttributeValue::Integer(number as i64))
            );
        }
    }

    #[test]
    fn a_set_that_is_missing_a_file_is_refused() {
        // Two files declared, one given.
        assert_eq!(
            GgufSet::new(vec![shard(0, 2, &["a.w"], None)]),
            Err(GgufError::IncompleteSplit { missing: vec![1] })
        );

        // Three declared, the middle one missing.
        assert_eq!(
            GgufSet::new(vec![
                shard(0, 3, &["a.w"], None),
                shard(2, 3, &["c.w"], None)
            ]),
            Err(GgufError::IncompleteSplit { missing: vec![1] })
        );
    }

    #[test]
    fn a_set_that_disagrees_with_itself_is_refused() {
        assert_eq!(
            GgufSet::new(vec![
                shard(0, 2, &["a.w"], None),
                shard(0, 2, &["b.w"], None)
            ]),
            Err(GgufError::DuplicateSplit { number: 0 })
        );

        assert_eq!(
            GgufSet::new(vec![
                shard(0, 2, &["a.w"], None),
                shard(1, 3, &["b.w"], None)
            ]),
            Err(GgufError::ConflictingSplit {
                first: 2,
                second: 3
            })
        );

        // Two files, neither saying which part of a checkpoint it is.
        assert_eq!(
            GgufSet::new(vec![
                GgufFile {
                    version: 3,
                    metadata: Vec::new(),
                    tensors: Vec::new(),
                    alignment: 32,
                    data_offset: 0
                };
                2
            ]),
            Err(GgufError::UnsplitSet { files: 2 })
        );
    }

    #[test]
    fn the_tensor_count_over_the_sequence_is_checked() {
        // Three tensors declared for the set, two held.
        assert_eq!(
            GgufSet::new(vec![
                shard(0, 2, &["a.w"], Some(3)),
                shard(1, 2, &["b.w"], Some(3))
            ]),
            Err(GgufError::TensorCountMismatch {
                declared: 3,
                counted: 2
            })
        );
    }

    #[test]
    fn one_file_is_a_set_of_one() {
        let file = GgufFile {
            version: 3,
            metadata: Vec::new(),
            tensors: Vec::new(),
            alignment: 32,
            data_offset: 0,
        };
        let set = GgufSet::new(vec![file]).expect("a whole checkpoint");

        assert_eq!(set.len(), 1);
        assert!(!set.is_empty());
        assert_eq!(set.tensor_count(), 0);
    }

    #[test]
    fn a_set_of_no_files_is_refused() {
        // A checkpoint is at least one file, so a set of none would be a tree whose Set node
        // says a checkpoint exists and holds nothing.
        assert_eq!(GgufSet::new(Vec::new()), Err(GgufError::EmptySet));
    }

    #[test]
    fn a_file_numbered_past_the_count_is_not_part_of_the_set() {
        // Two files declared, three supplied: the third is not part of this checkpoint, and a
        // completeness check that only looked for *missing* numbers would keep it.
        assert_eq!(
            GgufSet::new(vec![
                shard(0, 2, &["a.w"], None),
                shard(1, 2, &["b.w"], None),
                shard(2, 2, &["c.w"], None)
            ]),
            Err(GgufError::ExtraSplit {
                number: 2,
                count: 2
            })
        );
    }

    #[test]
    fn the_tensor_count_is_the_checkpoints_claim_not_the_first_files() {
        // The count is repeated by every file that declares it, so which file arrives first
        // cannot decide whether the claim is checked at all: here only the second file
        // declares it, and the claim holds.
        let set = GgufSet::new(vec![
            shard(1, 2, &["b.w"], None),
            shard(0, 2, &["a.w"], Some(2)),
        ])
        .expect("the claim holds");
        assert_eq!(set.tensor_count(), 2);

        // Two files declaring different counts is a disagreement about the checkpoint, and the
        // old check would have compared only the first against the count it happened to declare.
        assert_eq!(
            GgufSet::new(vec![
                shard(0, 2, &["a.w"], Some(2)),
                shard(1, 2, &["b.w"], Some(3))
            ]),
            Err(GgufError::ConflictingTensorCount {
                first: 2,
                second: 3
            })
        );
    }

    #[test]
    fn two_files_declaring_one_tensor_are_refused() {
        // A name is how a tensor is asked for, so two files answering to one name would make
        // `tensor` and `file_of` answer with whichever file came first.
        assert_eq!(
            GgufSet::new(vec![
                shard(0, 2, &["a.w"], None),
                shard(1, 2, &["a.w"], None)
            ]),
            Err(GgufError::DuplicateTensor {
                name: "a.w".to_string()
            })
        );
    }

    #[test]
    fn a_deserialized_set_is_validated_again() {
        // The invariants are the constructor's, so a document that was written from a good set
        // reads back, and one that was hand-edited into a bad set does not.
        let set = GgufSet::new(vec![
            shard(0, 2, &["a.w"], Some(2)),
            shard(1, 2, &["b.w"], Some(2)),
        ])
        .expect("a complete set");
        let written = serde_json::to_string(&set).expect("the set to serialize");
        assert_eq!(
            serde_json::from_str::<GgufSet>(&written).expect("the set to read back"),
            set
        );

        // The same two files with one of them mis-numbered: valid JSON, not a valid set.
        let broken = serde_json::to_string(&vec![
            shard(0, 2, &["a.w"], None),
            shard(0, 2, &["b.w"], None),
        ])
        .expect("the files to serialize");
        assert!(serde_json::from_str::<GgufSet>(&broken).is_err());
    }

    #[test]
    fn metadata_the_files_disagree_about_is_reported() {
        // Every file repeats the checkpoint's metadata, so two answers to one key is a
        // disagreement about the checkpoint — and keeping the first silently would be
        // recording a choice as if there had been nothing to choose.
        let agreed = GgufSet::new(vec![
            shard(0, 2, &["a.w"], None),
            shard(1, 2, &["b.w"], None),
        ])
        .expect("a complete set");
        assert!(agreed.disagreements().is_empty());
        assert_eq!(
            agreed.metadata_value("split.count"),
            Some(&GgufValue::Uint32(2))
        );

        let mut second = shard(1, 2, &["b.w"], None);
        second.metadata.push((
            "general.architecture".to_string(),
            GgufValue::String("qwen3".to_string()),
        ));
        let mut first = shard(0, 2, &["a.w"], None);
        first.metadata.push((
            "general.architecture".to_string(),
            GgufValue::String("llama".to_string()),
        ));

        let set = GgufSet::new(vec![first, second]).expect("still a complete set");
        assert_eq!(set.disagreements(), vec!["general.architecture"]);
        // The first file's answer is still what the set reports, and the tree says how many
        // keys the files disagree about.
        assert_eq!(
            set.metadata_value("general.architecture"),
            Some(&GgufValue::String("llama".to_string()))
        );
        let Uast::Tree(tree) = set.to_uast().expect("a tree") else {
            panic!("a spine tree");
        };
        let set_node = tree.body().expect("a body");
        assert_eq!(
            tree.node(set_node).attribute("disagreements"),
            Some(&AttributeValue::Integer(1))
        );
    }
}
