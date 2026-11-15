//! When the cycle collector runs on its own.

/// When the cycle collector runs while the program goes, in two
/// generations as Python's own collector does: the values watched since
/// the last collection are looked at once there are `threshold` of them,
/// and every watched value once those a young collection kept since the
/// last full one are a quarter of what that full one kept.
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
    /// How many values young collections kept since the last full one.
    pub promoted: usize,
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
            long_lived: 0,
        }
    }
}

impl Schedule {
    /// Whether a young collection is due.
    pub fn young_due(&self) -> bool {
        self.enabled
            && self.threshold != 0
            && i64::try_from(self.allocated).unwrap_or(i64::MAX) >= i64::from(self.threshold)
    }

    /// Whether the collection due should look at every watched value.
    pub fn full_due(&self) -> bool {
        self.promoted > self.long_lived / 4
    }
}
