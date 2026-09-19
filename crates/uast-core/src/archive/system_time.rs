use std::time::{Duration, SystemTime};

/// Serde helpers for optional timestamps that can predate the Unix epoch.
///
/// serde's built-in `SystemTime` implementation rejects values before 1970;
/// these helpers encode any timestamp as signed epoch seconds plus
/// nanoseconds instead.
pub mod option {
    use super::{from_epoch_parts, to_epoch_parts};
    use serde::{Deserialize, Deserializer, Serializer};
    use std::time::SystemTime;

    pub fn serialize<S>(time: &Option<SystemTime>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match time {
            None => serializer.serialize_none(),
            Some(time) => serializer.serialize_some(&to_epoch_parts(*time)),
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<SystemTime>, D::Error>
    where
        D: Deserializer<'de>,
    {
        match Option::<(i64, u32)>::deserialize(deserializer)? {
            None => Ok(None),
            Some((seconds, nanos)) => match from_epoch_parts(seconds, nanos) {
                Ok(time) => Ok(Some(time)),
                Err(message) => Err(serde::de::Error::custom(message)),
            },
        }
    }
}

/// Splits a timestamp into signed epoch seconds and nanoseconds, keeping
/// times before 1970 exact.
fn to_epoch_parts(time: SystemTime) -> (i64, u32) {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since) => (since.as_secs() as i64, since.subsec_nanos()),
        Err(error) => {
            let before = error.duration();
            let nanos = before.subsec_nanos();

            if nanos == 0 {
                (-(before.as_secs() as i64), 0)
            } else {
                (-(before.as_secs() as i64) - 1, 1_000_000_000 - nanos)
            }
        }
    }
}

/// Rebuilds a timestamp from signed epoch seconds and nanoseconds.
fn from_epoch_parts(seconds: i64, nanos: u32) -> Result<SystemTime, String> {
    if nanos >= 1_000_000_000 {
        return Err("nanosecond field out of range".to_string());
    }

    if seconds >= 0 {
        SystemTime::UNIX_EPOCH
            .checked_add(Duration::new(seconds as u64, nanos))
            .ok_or_else(|| "timestamp out of range".to_string())
    } else {
        let whole = seconds.unsigned_abs();
        let duration = if nanos == 0 {
            Duration::from_secs(whole)
        } else {
            Duration::new(whole - 1, 1_000_000_000 - nanos)
        };

        SystemTime::UNIX_EPOCH
            .checked_sub(duration)
            .ok_or_else(|| "timestamp out of range".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{from_epoch_parts, to_epoch_parts};
    use std::time::{Duration, SystemTime};

    #[test]
    fn epoch_parts_roundtrip_across_the_epoch() {
        let cases = [
            SystemTime::UNIX_EPOCH - Duration::from_millis(1_500),
            SystemTime::UNIX_EPOCH - Duration::from_secs(1),
            SystemTime::UNIX_EPOCH,
            SystemTime::UNIX_EPOCH + Duration::from_millis(250),
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        ];

        for time in cases {
            let (seconds, nanos) = to_epoch_parts(time);

            assert_eq!(
                from_epoch_parts(seconds, nanos).expect("expected valid parts"),
                time
            );
        }
    }

    #[test]
    fn epoch_parts_reject_out_of_range_nanos() {
        assert!(from_epoch_parts(0, 1_000_000_000).is_err());
    }
}
