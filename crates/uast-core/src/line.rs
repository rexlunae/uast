use crate::Fragment;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub fragments: Vec<Fragment>,
    pub ends_with_newline: bool,
}
