use serde::{Deserialize, Serialize};

/// How finely a capture's timestamps count time: a power of ten or of two of a
/// second, as pcapng's `if_tsresol` option writes it. pcap has only the first
/// two: microseconds, or nanoseconds when its magic number says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeResolution {
    /// Units of 10^-n seconds.
    Decimal(u8),
    /// Units of 2^-n seconds.
    Binary(u8),
}

impl TimeResolution {
    /// Microseconds, pcap's default and pcapng's.
    pub const MICROSECONDS: Self = Self::Decimal(6);
    /// Nanoseconds.
    pub const NANOSECONDS: Self = Self::Decimal(9);

    /// The resolution pcapng's `if_tsresol` byte names: the high bit picks
    /// powers of two, the rest is the exponent.
    pub const fn of_tsresol(byte: u8) -> Self {
        if byte & 0x80 == 0 {
            Self::Decimal(byte)
        } else {
            Self::Binary(byte & 0x7F)
        }
    }

    /// A count of units as nanoseconds, when it fits in 64 bits.
    pub fn nanoseconds(self, units: u64) -> Option<u64> {
        match self {
            Self::Decimal(exponent) if exponent <= 9 => {
                units.checked_mul(10u64.checked_pow(u32::from(9 - exponent))?)
            }
            Self::Decimal(exponent) => Some(units / 10u64.checked_pow(u32::from(exponent - 9))?),
            Self::Binary(exponent) => {
                let wide = (u128::from(units) * 1_000_000_000) >> exponent.min(127);
                u64::try_from(wide).ok()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TimeResolution;

    #[test]
    fn units_convert_to_nanoseconds() {
        assert_eq!(
            TimeResolution::MICROSECONDS.nanoseconds(1_500_000),
            Some(1_500_000_000)
        );
        assert_eq!(TimeResolution::NANOSECONDS.nanoseconds(7), Some(7));
        assert_eq!(TimeResolution::Decimal(12).nanoseconds(5_000), Some(5));
        assert_eq!(TimeResolution::of_tsresol(0x8A), TimeResolution::Binary(10));
        assert_eq!(
            TimeResolution::Binary(10).nanoseconds(1024),
            Some(1_000_000_000)
        );
        assert_eq!(TimeResolution::MICROSECONDS.nanoseconds(u64::MAX), None);
    }
}
