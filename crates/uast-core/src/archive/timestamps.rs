use serde::{Deserialize, Serialize};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Timestamps {
    #[serde(default, with = "crate::archive::system_time::option")]
    pub created: Option<SystemTime>,
    #[serde(default, with = "crate::archive::system_time::option")]
    pub modified: Option<SystemTime>,
    #[serde(default, with = "crate::archive::system_time::option")]
    pub accessed: Option<SystemTime>,
    #[serde(default, with = "crate::archive::system_time::option")]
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

    #[test]
    fn timestamps_serialize_before_the_unix_epoch() {
        let stamps = Timestamps {
            created: Some(SystemTime::UNIX_EPOCH - Duration::from_millis(1_500)),
            modified: Some(SystemTime::UNIX_EPOCH),
            accessed: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(42)),
            ..Timestamps::default()
        };

        let json = serde_json::to_string(&stamps).expect("expected serialization");
        let decoded: Timestamps = serde_json::from_str(&json).expect("expected deserialization");

        assert_eq!(decoded, stamps);
    }
}
