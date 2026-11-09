//! Unit prefixes.

use super::Factor;
use crate::Rational;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A unit prefix: the 24 SI prefixes (to ronna and quetta, 2022) and the
/// eight IEC binary prefixes.
///
/// The print symbol and the UCUM code differ only for micro, which UCUM
/// writes `u` because its codes are ASCII.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Prefix {
    /// quecto, 10^-30.
    Quecto,
    /// ronto, 10^-27.
    Ronto,
    /// yocto, 10^-24.
    Yocto,
    /// zepto, 10^-21.
    Zepto,
    /// atto, 10^-18.
    Atto,
    /// femto, 10^-15.
    Femto,
    /// pico, 10^-12.
    Pico,
    /// nano, 10^-9.
    Nano,
    /// micro, 10^-6.
    Micro,
    /// milli, 10^-3.
    Milli,
    /// centi, 10^-2.
    Centi,
    /// deci, 10^-1.
    Deci,
    /// deca, 10^1.
    Deca,
    /// hecto, 10^2.
    Hecto,
    /// kilo, 10^3.
    Kilo,
    /// mega, 10^6.
    Mega,
    /// giga, 10^9.
    Giga,
    /// tera, 10^12.
    Tera,
    /// peta, 10^15.
    Peta,
    /// exa, 10^18.
    Exa,
    /// zetta, 10^21.
    Zetta,
    /// yotta, 10^24.
    Yotta,
    /// ronna, 10^27.
    Ronna,
    /// quetta, 10^30.
    Quetta,
    /// kibi, 2^10.
    Kibi,
    /// mebi, 2^20.
    Mebi,
    /// gibi, 2^30.
    Gibi,
    /// tebi, 2^40.
    Tebi,
    /// pebi, 2^50.
    Pebi,
    /// exbi, 2^60.
    Exbi,
    /// zebi, 2^70.
    Zebi,
    /// yobi, 2^80.
    Yobi,
}

impl Prefix {
    /// Every prefix, SI from smallest to largest, then binary.
    pub const ALL: [Self; 32] = [
        Self::Quecto,
        Self::Ronto,
        Self::Yocto,
        Self::Zepto,
        Self::Atto,
        Self::Femto,
        Self::Pico,
        Self::Nano,
        Self::Micro,
        Self::Milli,
        Self::Centi,
        Self::Deci,
        Self::Deca,
        Self::Hecto,
        Self::Kilo,
        Self::Mega,
        Self::Giga,
        Self::Tera,
        Self::Peta,
        Self::Exa,
        Self::Zetta,
        Self::Yotta,
        Self::Ronna,
        Self::Quetta,
        Self::Kibi,
        Self::Mebi,
        Self::Gibi,
        Self::Tebi,
        Self::Pebi,
        Self::Exbi,
        Self::Zebi,
        Self::Yobi,
    ];

    /// The print symbol, as the SI Brochure writes it.
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Quecto => "q",
            Self::Ronto => "r",
            Self::Yocto => "y",
            Self::Zepto => "z",
            Self::Atto => "a",
            Self::Femto => "f",
            Self::Pico => "p",
            Self::Nano => "n",
            Self::Micro => "µ",
            Self::Milli => "m",
            Self::Centi => "c",
            Self::Deci => "d",
            Self::Deca => "da",
            Self::Hecto => "h",
            Self::Kilo => "k",
            Self::Mega => "M",
            Self::Giga => "G",
            Self::Tera => "T",
            Self::Peta => "P",
            Self::Exa => "E",
            Self::Zetta => "Z",
            Self::Yotta => "Y",
            Self::Ronna => "R",
            Self::Quetta => "Q",
            Self::Kibi => "Ki",
            Self::Mebi => "Mi",
            Self::Gibi => "Gi",
            Self::Tebi => "Ti",
            Self::Pebi => "Pi",
            Self::Exbi => "Ei",
            Self::Zebi => "Zi",
            Self::Yobi => "Yi",
        }
    }

    /// The UCUM code (case-sensitive form).
    pub const fn ucum(self) -> &'static str {
        match self {
            Self::Micro => "u",
            other => other.symbol(),
        }
    }

    /// The English name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Quecto => "quecto",
            Self::Ronto => "ronto",
            Self::Yocto => "yocto",
            Self::Zepto => "zepto",
            Self::Atto => "atto",
            Self::Femto => "femto",
            Self::Pico => "pico",
            Self::Nano => "nano",
            Self::Micro => "micro",
            Self::Milli => "milli",
            Self::Centi => "centi",
            Self::Deci => "deci",
            Self::Deca => "deca",
            Self::Hecto => "hecto",
            Self::Kilo => "kilo",
            Self::Mega => "mega",
            Self::Giga => "giga",
            Self::Tera => "tera",
            Self::Peta => "peta",
            Self::Exa => "exa",
            Self::Zetta => "zetta",
            Self::Yotta => "yotta",
            Self::Ronna => "ronna",
            Self::Quetta => "quetta",
            Self::Kibi => "kibi",
            Self::Mebi => "mebi",
            Self::Gibi => "gibi",
            Self::Tebi => "tebi",
            Self::Pebi => "pebi",
            Self::Exbi => "exbi",
            Self::Zebi => "zebi",
            Self::Yobi => "yobi",
        }
    }

    /// The scale the prefix multiplies by.
    pub const fn factor(self) -> Factor {
        let (ten, two) = match self {
            Self::Quecto => (-30, 0),
            Self::Ronto => (-27, 0),
            Self::Yocto => (-24, 0),
            Self::Zepto => (-21, 0),
            Self::Atto => (-18, 0),
            Self::Femto => (-15, 0),
            Self::Pico => (-12, 0),
            Self::Nano => (-9, 0),
            Self::Micro => (-6, 0),
            Self::Milli => (-3, 0),
            Self::Centi => (-2, 0),
            Self::Deci => (-1, 0),
            Self::Deca => (1, 0),
            Self::Hecto => (2, 0),
            Self::Kilo => (3, 0),
            Self::Mega => (6, 0),
            Self::Giga => (9, 0),
            Self::Tera => (12, 0),
            Self::Peta => (15, 0),
            Self::Exa => (18, 0),
            Self::Zetta => (21, 0),
            Self::Yotta => (24, 0),
            Self::Ronna => (27, 0),
            Self::Quetta => (30, 0),
            Self::Kibi => (0, 10),
            Self::Mebi => (0, 20),
            Self::Gibi => (0, 30),
            Self::Tebi => (0, 40),
            Self::Pebi => (0, 50),
            Self::Exbi => (0, 60),
            Self::Zebi => (0, 70),
            Self::Yobi => (0, 80),
        };
        let ratio = match Rational::from_integer(2).checked_pow(two) {
            Some(value) => value,
            None => panic!("2^80 fits an i128"),
        };
        match Factor::new(ratio, ten, 0) {
            Some(factor) => factor,
            None => panic!("every prefix factor fits"),
        }
    }

    /// The prefix a print symbol or UCUM code names. `µ` (U+00B5), `μ`
    /// (U+03BC) and `u` all name micro.
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        match symbol {
            "µ" | "μ" | "u" => Some(Self::Micro),
            _ => Self::ALL
                .into_iter()
                .find(|prefix| prefix.symbol() == symbol),
        }
    }
}

impl fmt::Display for Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[cfg(test)]
mod tests {
    use super::Prefix;
    use crate::Rational;
    use crate::quantity::Factor;

    #[test]
    fn symbols_round_trip_and_factors_are_exact() {
        for prefix in Prefix::ALL {
            assert_eq!(Prefix::from_symbol(prefix.symbol()), Some(prefix));
            assert_eq!(Prefix::from_symbol(prefix.ucum()), Some(prefix));
        }
        assert_eq!(Prefix::from_symbol("μ"), Some(Prefix::Micro));
        assert_eq!(
            Prefix::Kilo.factor(),
            Factor::new(Rational::ONE, 3, 0).unwrap()
        );
        assert_eq!(
            Prefix::Kibi.factor(),
            Factor::from_rational(Rational::from_integer(1024)).unwrap()
        );
        assert_eq!(Prefix::Quetta.factor().power_of_ten(), 30);
    }
}
