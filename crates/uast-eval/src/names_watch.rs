use std::cell::Cell;

/// Whether a map holds the members of a class that keeps where its members
/// are found (see [`Resolution`](crate::Resolution)): a key added to such a
/// map or removed from it changes that, and so does the map going, as when
/// the class's members are made another map.
#[derive(Default)]
pub(crate) struct NamesWatch(Cell<bool>);

impl NamesWatch {
    /// Has the map say from here on when its names change.
    pub(crate) fn begin(&self) {
        self.0.set(true);
    }

    /// The map's names have changed.
    pub(crate) fn changed(&self) {
        if self.0.get() {
            crate::resolution::names_changed();
        }
    }
}

impl Drop for NamesWatch {
    fn drop(&mut self) {
        self.changed();
    }
}
