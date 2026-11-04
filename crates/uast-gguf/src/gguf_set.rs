//! A checkpoint that may be written as several files.

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, GgufNode, NodeType, Span, TreeBuilder, Uast};

use crate::{GgufError, GgufFile, GgufSplit, GgufTensor, GgufValue};

/// The files one checkpoint is written as, in the order they declare.
///
/// A large container is split into numbered files and each file's tensor table
/// holds that file's tensors, so one file is a *slice* of a checkpoint rather
/// than a checkpoint. A set is the checkpoint: one tree whose set node holds a
/// model node per file, so a tensor's shard is the model it sits under and no
/// reference to the shard is needed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufSet {
    files: Vec<GgufFile>,
}

impl GgufSet {
    /// The set the given files make, refusing a sequence that does not tile the
    /// checkpoint it declares.
    ///
    /// A set must be complete — every number from zero to the declared count minus
    /// one appears exactly once — and every file must declare the same count.
    /// The files are held in that order, which need not be the order they were
    /// given in.
    pub fn new(mut files: Vec<GgufFile>) -> Result<Self, GgufError> {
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
        let missing: Vec<u32> = (0..count)
            .filter(|number| !numbers.contains(number))
            .collect();
        if !missing.is_empty() {
            return Err(GgufError::IncompleteSplit { missing });
        }

        // The tensor count over the sequence, when it is declared, is a claim
        // about the set rather than about one file.
        if let Some(declared_tensors) = declared[0].tensors {
            let counted = files.iter().map(|file| file.tensors.len()).sum::<usize>() as u64;
            if counted != u64::from(declared_tensors) {
                return Err(GgufError::TensorCountMismatch {
                    declared: declared_tensors,
                    counted,
                });
            }
        }

        files.sort_by_key(|file| file.split().map_or(0, |split| split.number));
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
    /// set.
    pub fn metadata_value(&self, key: &str) -> Option<&GgufValue> {
        self.files.iter().find_map(|file| file.metadata_value(key))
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
}
