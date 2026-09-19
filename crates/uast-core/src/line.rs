use crate::Fragment;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub fragments: Vec<Fragment>,
    pub ends_with_newline: bool,
}
