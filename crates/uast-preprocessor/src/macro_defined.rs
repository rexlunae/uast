use std::rc::Rc;

/// Where a macro was defined: its name's file (an index into
/// [`crate::Preprocessed::files`]) and byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroDefined {
    pub name: Rc<str>,
    pub file: u32,
    pub offset: u32,
}
