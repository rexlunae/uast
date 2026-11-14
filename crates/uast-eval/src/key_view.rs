use crate::Key;
use crate::key_ref::KeyRef;
use std::borrow::Borrow;
use std::hash::{Hash, Hasher};

/// What a map's index can be searched by: a [`Key`], or a string's text
/// for a string key.
pub(crate) trait KeyView {
    fn view(&self) -> KeyRef<'_>;
}

impl KeyView for Key {
    fn view(&self) -> KeyRef<'_> {
        match self {
            Key::Str(s) => KeyRef::Str(s),
            other => KeyRef::Other(other),
        }
    }
}

impl KeyView for &str {
    fn view(&self) -> KeyRef<'_> {
        KeyRef::Str(self)
    }
}

impl<'a> Borrow<dyn KeyView + 'a> for Key {
    fn borrow(&self) -> &(dyn KeyView + 'a) {
        self
    }
}

impl Hash for dyn KeyView + '_ {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.view().hash(h)
    }
}

impl PartialEq for dyn KeyView + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.view() == other.view()
    }
}

impl Eq for dyn KeyView + '_ {}
