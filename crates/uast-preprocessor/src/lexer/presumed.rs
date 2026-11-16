use std::rc::Rc;

/// Where the `#line` directives put a token.
#[derive(Debug, Clone, Default)]
pub(crate) enum Presumed {
    /// Not read from its file as text (a directive made it): the marks of
    /// the reading of its file under way apply.
    #[default]
    Unread,
    /// Read where no mark of its reading came before it: it is where it
    /// was written.
    Physical,
    /// Moved by a mark of its reading: its line, and the name a mark gave
    /// its file (`None`: its own path).
    Moved(u32, Option<Rc<str>>),
}
