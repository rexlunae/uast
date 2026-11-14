use crate::index_of::IndexOf;
use crate::text_index::TextIndex;
use std::rc::Rc;

/// The character indexes of the long strings indexed most recently, so that
/// a program stepping through a string by position (a parser reading
/// `text[pos]`) finds each character in constant time.
#[derive(Default)]
pub(crate) struct TextIndexes {
    entries: Vec<TextIndex>,
    /// The entry replaced next.
    next: usize,
}

impl TextIndexes {
    /// How many strings are remembered at once: enough for a program
    /// stepping through a few strings in turn.
    const KEPT: usize = 4;
    /// Strings this short are walked each time; an index would cost more
    /// than it saves.
    const SHORT: usize = 32;

    /// The index of `text`, made now when `text` is not among the recent.
    pub(crate) fn of(&mut self, text: &Rc<str>) -> IndexOf<'_> {
        if text.len() <= Self::SHORT {
            return IndexOf::Made(TextIndex::new(text.clone()));
        }
        if let Some(at) = self.entries.iter().position(|e| Rc::ptr_eq(&e.text, text)) {
            return IndexOf::Kept(&self.entries[at]);
        }
        let index = TextIndex::new(text.clone());
        let at = if self.entries.len() < Self::KEPT {
            self.entries.push(index);
            self.entries.len() - 1
        } else {
            let at = self.next;
            self.entries[at] = index;
            at
        };
        self.next = (at + 1) % Self::KEPT;
        IndexOf::Kept(&self.entries[at])
    }
}
