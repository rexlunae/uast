use crate::text_index::TextIndex;

/// A string's index, either remembered or made for one use.
pub(crate) enum IndexOf<'a> {
    Kept(&'a TextIndex),
    Made(TextIndex),
}

impl std::ops::Deref for IndexOf<'_> {
    type Target = TextIndex;

    fn deref(&self) -> &TextIndex {
        match self {
            IndexOf::Kept(index) => index,
            IndexOf::Made(index) => index,
        }
    }
}
