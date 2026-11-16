use super::{Kind, Origin};
use std::rc::Rc;

#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    pub(crate) text: Rc<str>,
    /// Whitespace comes before it on its line.
    pub(crate) space: bool,
    /// It is the first token of its line.
    pub(crate) line_start: bool,
    pub(crate) origin: Origin,
    /// Where its spelling ends in the file, past any line splices.
    pub(crate) end: u32,
    /// Macros it may no longer expand (its hide set).
    pub(crate) hide: Option<Rc<Vec<Rc<str>>>>,
    /// The outermost macro whose use made it, kept apart from `hide`,
    /// which only governs rescanning.
    pub(crate) from: Option<Rc<str>>,
    /// Part of a comment of assembly (a `#` line that is no directive):
    /// passed on as written, never expanded, and no part of a macro call.
    pub(crate) comment: bool,
    /// A constant macro's use kept as its name, and what it stands for
    /// ([`crate::Config::keep_constants`]).
    pub(crate) kept: Option<Rc<super::Kept>>,
    /// The line and name a `#line` directive of the reading of its file
    /// gave it, taken when it was read from that file (a token a macro
    /// made has its use's): `None` when no directive before it did.
    pub(crate) presumed: Option<(u32, Option<Rc<str>>)>,
}

impl Token {
    pub(crate) fn is(&self, kind: Kind, text: &str) -> bool {
        self.kind == kind && &*self.text == text
    }
    pub(crate) fn punct(&self, text: &str) -> bool {
        self.is(Kind::Punct, text)
    }
    pub(crate) fn hidden(&self, name: &str) -> bool {
        self.hide
            .as_ref()
            .is_some_and(|set| set.iter().any(|n| &**n == name))
    }
}
