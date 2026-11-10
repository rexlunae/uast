#[allow(unused_imports)]
use super::*;

/// A struct or union tag and, once its definition is seen, its members.
#[derive(Debug, Clone)]
pub(crate) struct CRecord {
    pub(crate) union: bool,
    pub(crate) members: Option<Vec<(String, CType)>>,
}
