use crate::index_of::IndexOf;
use crate::text_index::TextIndex;
use std::rc::Rc;

/// The character indexes of the long strings indexed most recently, so that
/// a program stepping through a string by position (a parser reading
/// `text[pos]`, or looking for something from `pos` on) finds each
/// character in constant time.
#[derive(Default)]
pub(crate) struct TextIndexes {
    /// The one asked for last is first. A string a program keeps coming
    /// back to stays, however many others are indexed between two of its
    /// uses, as long as they are fewer than are kept.
    entries: Vec<TextIndex>,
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
        match self.entries.iter().position(|e| Rc::ptr_eq(&e.text, text)) {
            Some(at) => self.entries[..=at].rotate_right(1),
            None => {
                self.entries.truncate(Self::KEPT - 1);
                self.entries.insert(0, TextIndex::new(text.clone()));
            }
        }
        IndexOf::Kept(&self.entries[0])
    }
}
