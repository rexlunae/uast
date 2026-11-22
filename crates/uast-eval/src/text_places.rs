//! Where the characters of a string are, for a host's own work on text.

use crate::{IndexOf, Interpreter};
use std::rc::Rc;

impl Interpreter {
    /// Where each character of `text` starts. A long string asked about
    /// recently is not walked again, so a host looking from one position
    /// after another through it (`text.find(x, pos)` in a loop) pays for
    /// what it looks at and no more.
    pub fn text_index(&mut self, text: &Rc<str>) -> IndexOf<'_> {
        self.text_indexes.of(text)
    }
}
