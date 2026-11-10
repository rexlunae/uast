#[allow(unused_imports)]
use super::*;

/// One C source file with its syntax tree.
pub struct SourceFile<'a> {
    pub path: &'a str,
    pub source: &'a str,
    pub tree: &'a Tree,
}
