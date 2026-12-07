use super::Unit;
use std::fmt;

/// The length units the mesh and CAD interchange formats name.
///
/// Each format names its unit from a short closed table (3MF's `unit`,
/// COLLADA's `meter`, IGES's units flag and name). The table yields one of
/// these, and the [`Unit`] and the UCUM code a reader records are both derived
/// from it, so the code is never parsed back from a literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LengthUnit {
    /// `um`
    Micron,
    /// `mm`
    Millimetre,
    /// `cm`
    Centimetre,
    /// `m`
    Metre,
    /// `km`
    Kilometre,
    /// `[in_i]`
    Inch,
    /// `[ft_i]`
    Foot,
    /// `[yd_i]`
    Yard,
    /// `[mi_i]`
    Mile,
    /// `[mil_i]`, a thousandth of an inch.
    Mil,
    /// `10*-6.[in_i]`, a millionth of an inch.
    MicroInch,
}

impl LengthUnit {
    /// Every length unit.
    pub const ALL: [Self; 11] = [
        Self::Micron,
        Self::Millimetre,
        Self::Centimetre,
        Self::Metre,
        Self::Kilometre,
        Self::Inch,
        Self::Foot,
        Self::Yard,
        Self::Mile,
        Self::Mil,
        Self::MicroInch,
    ];

    /// The unit's UCUM code.
    pub const fn ucum(self) -> &'static str {
        match self {
            Self::Micron => "um",
            Self::Millimetre => "mm",
            Self::Centimetre => "cm",
            Self::Metre => "m",
            Self::Kilometre => "km",
            Self::Inch => "[in_i]",
            Self::Foot => "[ft_i]",
            Self::Yard => "[yd_i]",
            Self::Mile => "[mi_i]",
            Self::Mil => "[mil_i]",
            Self::MicroInch => "10*-6.[in_i]",
        }
    }

    /// The unit as a [`Unit`].
    pub fn unit(self) -> Unit {
        // Every code is UCUM, which the tests check for each variant, so the
        // fallback is never taken.
        Unit::from_ucum(self.ucum()).unwrap_or_default()
    }
}

impl fmt::Display for LengthUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.ucum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_is_a_length_in_ucum() {
        for length in LengthUnit::ALL {
            let unit = Unit::from_ucum(length.ucum()).expect("a UCUM code");
            assert!(!unit.is_one(), "{length}");
            assert_eq!(unit, length.unit());
            assert_eq!(
                unit.dimension(),
                Unit::from_ucum("m").unwrap().dimension(),
                "{length}"
            );
        }
    }
}
