//! When the cycle collector runs on its own.

/// When the cycle collector runs while the program goes, in three
/// generations as Python's own collector does: the values watched since
/// the last collection are looked at once there are `threshold` of them
/// and a quarter as many as the last full collection kept (what a
/// program with a lot to keep builds and lets go of has then mostly been
/// let go of, and is freed there instead of being looked at again);
/// those watched since the last full collection once the young
/// collections kept a quarter of what that full one kept; and every
/// watched value once a quarter as many again outlived that, or once the
/// young collections kept as many as the full one did. A program
/// that only builds up gains nothing from the middle one, so it is run
/// while the last collection to look at those values freed a good part
/// of them, and the full one is run in its place while not.
pub(crate) struct Schedule {
    /// Whether it runs on its own at all (Python's `gc.enable`).
    pub enabled: bool,
    /// How many values may be watched before a young collection; 0 stops
    /// it running on its own and one below 0 runs it on every value, as
    /// Python's `gc.set_threshold` does with them.
    pub threshold: i32,
    /// How many have been since the last collection.
    pub allocated: usize,
    /// Where in the watched values those watched since the last
    /// collection start.
    pub young: usize,
    /// How many values young collections kept since the recent values
    /// were last collected.
    pub promoted: usize,
    /// How many values young collections kept since the last full one.
    pub outlived: usize,
    /// Where in the watched values those watched since the last full
    /// collection start.
    pub recent: usize,
    /// Whether the last collection that looked at the values watched
    /// since a full one freed at least a quarter of them.
    pub recent_pays: bool,
    /// How often each generation was collected, and how many values
    /// those collections freed: the young one, the one of the values
    /// watched since a full collection, and the full one.
    pub collections: [(usize, usize); 3],
    /// How many the last full collection kept.
    pub long_lived: usize,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule {
            enabled: true,
            threshold: 2000,
            allocated: 0,
            young: 0,
            promoted: 0,
            outlived: 0,
            recent: 0,
            recent_pays: false,
            collections: [(0, 0); 3],
            long_lived: 0,
        }
    }
}

impl Schedule {
    /// Whether a young collection is due: enough values were watched
    /// since the last collection, for the threshold and for how much the
    /// program keeps.
    pub fn young_due(&self) -> bool {
        self.enabled
            && self.threshold != 0
            && i64::try_from(self.allocated).unwrap_or(i64::MAX) >= i64::from(self.threshold)
            && (self.threshold < 0 || self.allocated >= self.long_lived / 4)
    }

    /// Whether the collection due should look at every value watched
    /// since the last full collection, not only the young ones.
    pub fn recent_due(&self) -> bool {
        self.promoted > self.long_lived / 4
    }

    /// Notes a collection of `generation` (0 the young one, 2 the full
    /// one) that freed `freed` values.
    pub fn collected(&mut self, generation: usize, freed: usize) {
        if let Some((runs, all)) = self.collections.get_mut(generation) {
            *runs += 1;
            *all += freed;
        }
    }

    /// Notes that a collection looking at `looked` values watched since
    /// the last full one freed `freed` values.
    pub fn looked_at_recent(&mut self, looked: usize, freed: usize) {
        self.recent_pays = freed.saturating_mul(4) >= looked && freed > 0;
    }

    /// Whether every watched value should be looked at whatever the
    /// collections of the recent ones free: a cycle among the old values
    /// that the program let go of is freed by no other collection.
    pub fn full_overdue(&self) -> bool {
        self.outlived > self.long_lived
    }

    /// Whether every watched value should be looked at, `kept` values
    /// having outlived a collection of those watched since the last time.
    pub fn full_due(&self, kept: usize) -> bool {
        kept > self.long_lived / 4
    }
}

#[cfg(test)]
mod tests {
    use super::Schedule;

    /// A schedule that has watched `allocated` values since the last
    /// collection, the last full one having kept `long_lived`.
    fn schedule(threshold: i32, long_lived: usize, allocated: usize) -> Schedule {
        Schedule {
            threshold,
            long_lived,
            allocated,
            ..Schedule::default()
        }
    }

    #[test]
    fn a_young_collection_is_due_at_the_threshold_when_little_is_kept() {
        assert!(!schedule(2000, 0, 1999).young_due());
        assert!(schedule(2000, 0, 2000).young_due());
        // A quarter of what is kept is no more than the threshold.
        assert!(!schedule(2000, 8000, 1999).young_due());
        assert!(schedule(2000, 8000, 2000).young_due());
    }

    #[test]
    fn a_young_collection_waits_for_a_quarter_of_what_is_kept() {
        assert!(!schedule(2000, 12_000, 2000).young_due());
        assert!(!schedule(2000, 12_000, 2999).young_due());
        assert!(schedule(2000, 12_000, 3000).young_due());
        assert!(schedule(2000, 12_000, 3001).young_due());
    }

    #[test]
    fn a_threshold_of_zero_never_collects_however_much_is_watched() {
        assert!(!schedule(0, 0, 1_000_000).young_due());
        assert!(!schedule(0, 12_000, 1_000_000).young_due());
    }

    #[test]
    fn a_threshold_below_zero_collects_on_every_value_whatever_is_kept() {
        assert!(schedule(-1, 0, 1).young_due());
        assert!(schedule(-1, 12_000, 1).young_due());
        assert!(schedule(-1, 12_000_000, 1).young_due());
    }

    #[test]
    fn a_collector_turned_off_is_never_due() {
        let mut off = schedule(2000, 12_000, 1_000_000);
        off.enabled = false;
        assert!(!off.young_due());
        let mut off = schedule(-1, 0, 1);
        off.enabled = false;
        assert!(!off.young_due());
    }
}
