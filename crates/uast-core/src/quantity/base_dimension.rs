//! The base dimensions a [`Dimension`](super::Dimension) is a product of.

use serde::{Deserialize, Serialize};
use std::fmt;

/// One base dimension: the seven of the SI, and plane angle.
///
/// The SI counts the radian as dimensionless, but FMI's `BaseUnit` and UCUM
/// both give it its own base, and a model that says a joint limit is `1.57`
/// in radians means something different from `1.57` plain. Angle is therefore
/// tracked, and [`Dimension::is_dimensionless`](super::Dimension::is_dimensionless)
/// answers the SI's question by ignoring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BaseDimension {
    /// Length, base unit the metre.
    Length,
    /// Mass, base unit the kilogram.
    Mass,
    /// Time, base unit the second.
    Time,
    /// Electric current, base unit the ampere.
    ElectricCurrent,
    /// Thermodynamic temperature, base unit the kelvin.
    Temperature,
    /// Amount of substance, base unit the mole.
    AmountOfSubstance,
    /// Luminous intensity, base unit the candela.
    LuminousIntensity,
    /// Plane angle, base unit the radian.
    PlaneAngle,
}

impl BaseDimension {
    /// Every base dimension, in the order a [`Dimension`](super::Dimension)
    /// stores its exponents.
    pub const ALL: [Self; 8] = [
        Self::Length,
        Self::Mass,
        Self::Time,
        Self::ElectricCurrent,
        Self::Temperature,
        Self::AmountOfSubstance,
        Self::LuminousIntensity,
        Self::PlaneAngle,
    ];

    /// The position of this dimension's exponent.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The conventional dimension symbol (ISO 80000-1): `L`, `M`, `T`, `I`,
    /// `Θ`, `N`, `J`, and `A` for angle, which ISO does not assign.
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Length => "L",
            Self::Mass => "M",
            Self::Time => "T",
            Self::ElectricCurrent => "I",
            Self::Temperature => "Θ",
            Self::AmountOfSubstance => "N",
            Self::LuminousIntensity => "J",
            Self::PlaneAngle => "A",
        }
    }

    /// The name FMI's `<BaseUnit>` gives this dimension's exponent attribute.
    pub const fn fmi_attribute(self) -> &'static str {
        match self {
            Self::Length => "m",
            Self::Mass => "kg",
            Self::Time => "s",
            Self::ElectricCurrent => "A",
            Self::Temperature => "K",
            Self::AmountOfSubstance => "mol",
            Self::LuminousIntensity => "cd",
            Self::PlaneAngle => "rad",
        }
    }
}

impl fmt::Display for BaseDimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}
