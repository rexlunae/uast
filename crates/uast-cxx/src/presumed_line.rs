//! Where a `#line` directive says a token is.

use std::rc::Rc;

/// The line a token is on as the `#line` directives and line markers
/// before it in its reading of its file say, and the name they gave the
/// file (`None`: its own path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresumedLine {
    pub line: u32,
    pub name: Option<Rc<str>>,
}
