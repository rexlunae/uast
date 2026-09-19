use serde::{Deserialize, Serialize};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Timestamps {
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub changed: Option<SystemTime>,
}

#[cfg(test)]
mod tests {
    use super::Timestamps;
    use std::time::{Duration, SystemTime};

    #[test]
    fn timestamps_hold_file_system_times() {
        let stamps = Timestamps {
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
            ..Timestamps::default()
        };

        assert!(stamps.created.is_none());
        assert!(stamps.modified.is_some());
        assert!(stamps.accessed.is_none());
        assert!(stamps.changed.is_none());
    }
}
