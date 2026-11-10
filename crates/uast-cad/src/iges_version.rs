//! The edition of IGES a file says it follows.

use serde::{Deserialize, Serialize};

/// The version flag of an IGES global section (parameter 23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum IgesVersion {
    /// 1: IGES 1.0.
    V1_0,
    /// 2: ANSI Y14.26M-1981.
    Ansi1981,
    /// 3: IGES 2.0.
    V2_0,
    /// 4: IGES 3.0.
    V3_0,
    /// 5: ASME/ANSI Y14.26M-1987.
    Asme1987,
    /// 6: IGES 4.0.
    V4_0,
    /// 7: ASME Y14.26M-1989.
    Asme1989,
    /// 8: IGES 5.0.
    V5_0,
    /// 9: IGES 5.1.
    V5_1,
    /// 10: USPRO/IPO-100, IGES 5.2.
    V5_2,
    /// 11: IGES 5.3.
    V5_3,
}

impl IgesVersion {
    /// Every version, in flag order.
    pub const ALL: [Self; 11] = [
        Self::V1_0,
        Self::Ansi1981,
        Self::V2_0,
        Self::V3_0,
        Self::Asme1987,
        Self::V4_0,
        Self::Asme1989,
        Self::V5_0,
        Self::V5_1,
        Self::V5_2,
        Self::V5_3,
    ];

    /// The version flag that names this version.
    pub const fn flag(self) -> u8 {
        self as u8 + 1
    }

    /// The version a flag names.
    pub fn from_flag(flag: i64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|version| i64::from(version.flag()) == flag)
    }

    /// The version this gives the `iges` language, as in `code:iges@5.3`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::V1_0 => "1.0",
            Self::Ansi1981 => "y14.26m-1981",
            Self::V2_0 => "2.0",
            Self::V3_0 => "3.0",
            Self::Asme1987 => "y14.26m-1987",
            Self::V4_0 => "4.0",
            Self::Asme1989 => "y14.26m-1989",
            Self::V5_0 => "5.0",
            Self::V5_1 => "5.1",
            Self::V5_2 => "5.2",
            Self::V5_3 => "5.3",
        }
    }
}
