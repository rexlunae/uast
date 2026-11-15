use crate::Key;
use crate::key_ref::KeyRef;
use crate::key_view::KeyView;
use hashbrown::HashTable;
use rustc_hash::FxHasher;
use std::hash::{Hash, Hasher};

/// Where each key of a [`Map`](crate::Map) is among its entries.
///
/// A small map (an object's fields, most often) keeps no table: its few
/// keys are compared in turn, which costs less than hashing and keeps an
/// object's fields to the entries themselves. Once it holds more than
/// [`Positions::SMALL`] entries, a table of positions is kept, hashed by
/// the entries' own keys, so that no key is held twice.
#[derive(Clone, Default)]
pub(crate) struct Positions {
    table: HashTable<usize>,
    /// Whether the table is kept (the map grew past `SMALL`).
    indexed: bool,
}

/// What a position is found among: each entry's key, or none where one
/// was removed.
pub(crate) trait Keyed {
    fn key_at(&self, at: usize) -> Option<&Key>;
    fn count(&self) -> usize;
}

impl Positions {
    /// The most entries a map has without a table.
    const SMALL: usize = 8;

    fn hash_of(key: &KeyRef<'_>) -> u64 {
        let mut h = FxHasher::default();
        key.hash(&mut h);
        h.finish()
    }

    /// The position of the entry whose key is `key`.
    pub(crate) fn find(&self, entries: &impl Keyed, key: KeyRef<'_>) -> Option<usize> {
        if !self.indexed {
            return (0..entries.count())
                .find(|&at| entries.key_at(at).is_some_and(|k| k.view() == key));
        }
        self.table
            .find(Self::hash_of(&key), |&at| {
                entries.key_at(at).is_some_and(|k| k.view() == key)
            })
            .copied()
    }

    /// Notes the entry just set at `at` (the last), with key `key`.
    pub(crate) fn added(&mut self, entries: &impl Keyed, at: usize, key: &Key) {
        if self.indexed {
            self.table
                .insert_unique(Self::hash_of(&key.view()), at, |&p| {
                    Self::hash_of(&entries.key_at(p).expect("an entry is indexed").view())
                });
        } else if entries.count() > Self::SMALL {
            self.rebuild(entries);
        }
    }

    /// Forgets the entry at `at`, whose key is `key`, before it goes.
    pub(crate) fn removed(&mut self, at: usize, key: &Key) {
        if !self.indexed {
            return;
        }
        if let Ok(found) = self
            .table
            .find_entry(Self::hash_of(&key.view()), |&p| p == at)
        {
            found.remove();
        }
    }

    /// Indexes the entries again (after they moved, or to start indexing).
    pub(crate) fn rebuild(&mut self, entries: &impl Keyed) {
        self.table.clear();
        self.indexed = entries.count() > Self::SMALL;
        if !self.indexed {
            return;
        }
        for at in 0..entries.count() {
            if let Some(k) = entries.key_at(at) {
                let h = Self::hash_of(&k.view());
                self.table.insert_unique(h, at, |&p| {
                    Self::hash_of(&entries.key_at(p).expect("an entry is indexed").view())
                });
            }
        }
    }

    pub(crate) fn shrink_to_fit(&mut self, entries: &impl Keyed) {
        self.table.shrink_to_fit(|&p| {
            Self::hash_of(&entries.key_at(p).expect("an entry is indexed").view())
        });
    }

    pub(crate) fn clear(&mut self) {
        self.table = HashTable::new();
        self.indexed = false;
    }
}
