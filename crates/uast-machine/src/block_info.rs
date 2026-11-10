use crate::abbreviation_op::AbbreviationOp;

/// What an LLVM bitstream's `BLOCKINFO` block says about one kind of block: the
/// abbreviations every block of that id starts with, and any names it gives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BlockInfo {
    /// The block id this describes.
    pub(crate) id: u64,
    /// Abbreviations every block of this id starts with, numbered from 4.
    pub(crate) abbreviations: Vec<Vec<AbbreviationOp>>,
    /// The block's name, from a `BLOCKNAME` record.
    pub(crate) name: Option<String>,
    /// Record names, from `SETRECORDNAME` records, by code.
    pub(crate) record_names: Vec<(u64, String)>,
}

impl BlockInfo {
    /// What is known of block `id`: nothing yet.
    pub(crate) fn new(id: u64) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }

    /// The name this gives record `code`, if it gives one.
    pub(crate) fn record_name(&self, code: u64) -> Option<&str> {
        self.record_names
            .iter()
            .find(|(named, _)| *named == code)
            .map(|(_, name)| name.as_str())
    }
}
