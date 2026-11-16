use crate::{bridge_step::BridgeStep, lexer::Token, syntax::Reader};
use std::{collections::VecDeque, rc::Rc};
use uast_core::NodeId;

/// A file being read: its syntax tree, walked item by item.
pub(crate) struct FileState {
    pub(crate) reader: Rc<Reader>,
    /// Which search directory it was found in, for `#include_next`.
    pub(crate) found_in: Option<usize>,
    /// The groups being walked, innermost last, and the next child of each.
    pub(crate) frames: Vec<(NodeId, usize)>,
    /// Tokens of the current text line not yet read.
    pub(crate) ready: VecDeque<Token>,
    /// What is left of the cxx bridges included here, read before the
    /// file's next line.
    pub(crate) bridge: VecDeque<BridgeStep>,
    /// The `#line` directives and line markers this reading of the file
    /// has read so far: another reading of it has its own.
    pub(crate) marks: Vec<crate::LineMark>,
}
