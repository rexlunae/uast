use std::time::{Duration, SystemTime};

/// Serde helpers for optional timestamps that can predate the Unix epoch.
///
/// serde's built-in `SystemTime` implementation rejects values before 1970;
/// these helpers encode any timestamp as signed epoch seconds plus
/// nanoseconds instead.
pub mod option {
    use super::{from_epoch_parts, to_epoch_parts};
    use serde::{Deserialize, Deserializer, Serializer, de, ser};
    use std::time::SystemTime;

    pub fn serialize<S>(time: &Option<SystemTime>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match time {
            None => serializer.serialize_none(),
            Some(time) => match to_epoch_parts(*time) {
                Ok(parts) => serializer.serialize_some(&parts),
                Err(message) => Err(ser::Error::custom(message)),
            },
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
/// times before 1970 exact. The exact `-2^63` seconds boundary is preserved
/// as `(i64::MIN, 0)`; anything outside the `(i64, u32)` representation
/// returns an error instead of overflowing.
fn to_epoch_parts(time: SystemTime) -> Result<(i64, u32), String> {
    /// One second past `i64::MIN`, the largest duration before the epoch the
    /// representation can hold.
    const NEG_LIMIT: u64 = (i64::MAX as u64) + 1;

    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since) => {
            if since.as_secs() > i64::MAX as u64 {
                return Err("timestamp out of range".to_string());
            }
            Ok((since.as_secs() as i64, since.subsec_nanos()))
        }
        Err(error) => {
            let before = error.duration();
            let secs = before.as_secs();
            let nanos = before.subsec_nanos();

            if secs > NEG_LIMIT || (secs == NEG_LIMIT && nanos > 0) {
                return Err("timestamp out of range".to_string());
            }

            let seconds = (-(secs as i128)) as i64;
            if nanos == 0 {
                Ok((seconds, 0))
            } else {
                Ok((seconds - 1, 1_000_000_000 - nanos))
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
            let (seconds, nanos) = to_epoch_parts(time).expect("expected representable parts");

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

    #[test]
    fn extreme_pre_epoch_timestamps_stay_within_the_representation() {
        // Exactly -2^63 seconds is representable as (i64::MIN, 0) on
        // platforms whose SystemTime can hold such a value.
        if let Some(time) = SystemTime::UNIX_EPOCH.checked_sub(Duration::from_secs(1 << 63)) {
            assert_eq!(
                to_epoch_parts(time).expect("expected representable parts"),
                (i64::MIN, 0)
            );
        }

        // One second further cannot be represented as (i64, u32) and must be
        // reported as an error instead of overflowing.
        if let Some(time) = SystemTime::UNIX_EPOCH.checked_sub(Duration::from_secs((1 << 63) + 1)) {
            assert!(to_epoch_parts(time).is_err());
        }
    }
}
