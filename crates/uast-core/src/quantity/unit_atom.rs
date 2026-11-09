//! One unit of the catalog.

use super::{Dimension, Factor, unit_catalog::ATOMS};
use crate::Rational;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// A named unit from the catalog: the metre, the pound, the degree Celsius.
///
/// Units are a closed vocabulary with defined meaning, so an atom is a row of
/// a fixed table rather than a string; it is found by print symbol, alias or
/// UCUM code and serializes as its UCUM code where it has one.
///
/// A value in an atom converts to the coherent SI unit of its dimension as
/// `(value + offset) × factor`. Only the affine temperature scales (°C, °F)
/// have an offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnitAtom {
    symbol: &'static str,
    ucum: Option<&'static str>,
    name: &'static str,
    aliases: &'static [&'static str],
    dimension: Dimension,
    factor: Factor,
    offset: Option<Rational>,
    metric: bool,
}

impl UnitAtom {
    #[allow(clippy::too_many_arguments)]
    pub(crate) const fn from_row(
        symbol: &'static str,
        ucum: Option<&'static str>,
        name: &'static str,
        aliases: &'static [&'static str],
        dimension: Dimension,
        factor: Factor,
        offset: Option<Rational>,
        metric: bool,
    ) -> Self {
        Self {
            symbol,
            ucum,
            name,
            aliases,
            dimension,
            factor,
            offset,
            metric,
        }
    }

    /// Every atom in the catalog.
    pub fn all() -> impl Iterator<Item = Self> {
        ATOMS.iter().copied()
    }

    /// The atom a print symbol or alias names (`m`, `Ω`, `ohm`, `°C`, `degC`),
    /// falling back to its UCUM code (`Cel`, `[in_i]`).
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::all()
            .find(|atom| atom.symbol == symbol || atom.aliases.contains(&symbol))
            .or_else(|| Self::from_ucum(symbol))
    }

    /// The atom a case-sensitive UCUM code names.
    pub fn from_ucum(code: &str) -> Option<Self> {
        Self::all().find(|atom| atom.ucum == Some(code))
    }

    /// The print symbol, as the SI Brochure or common practice writes it.
    pub const fn symbol(self) -> &'static str {
        self.symbol
    }

    /// The UCUM code, for the atoms UCUM defines.
    pub const fn ucum(self) -> Option<&'static str> {
        self.ucum
    }

    /// The English name.
    pub const fn name(self) -> &'static str {
        self.name
    }

    /// Other print spellings that name this atom.
    pub const fn aliases(self) -> &'static [&'static str] {
        self.aliases
    }

    /// The dimension.
    pub const fn dimension(self) -> Dimension {
        self.dimension
    }

    /// The scale to the coherent SI unit of the dimension.
    pub const fn factor(self) -> Factor {
        self.factor
    }

    /// The offset added before scaling, for an affine temperature scale.
    pub const fn offset(self) -> Option<Rational> {
        self.offset
    }

    /// Whether the atom takes prefixes (`km`, `mL`, `MeV`).
    pub const fn is_metric(self) -> bool {
        self.metric
    }
}

impl fmt::Display for UnitAtom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol)
    }
}

impl TryFrom<String> for UnitAtom {
    type Error = super::UnitError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::from_ucum(&value)
            .or_else(|| Self::from_symbol(&value))
            .ok_or_else(|| super::UnitError::new(format!("{value:?} is not a known unit")))
    }
}

impl From<UnitAtom> for String {
    fn from(value: UnitAtom) -> Self {
        value.ucum.unwrap_or(value.symbol).to_string()
    }
}

impl Serialize for UnitAtom {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.ucum.unwrap_or(self.symbol))
    }
}

impl<'de> Deserialize<'de> for UnitAtom {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::try_from(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::UnitAtom;
    use crate::quantity::{BaseDimension, Dimension};
    use std::collections::HashSet;

    #[test]
    fn every_spelling_names_one_atom() {
        let mut print = HashSet::new();
        let mut ucum = HashSet::new();
        for atom in UnitAtom::all() {
            assert!(print.insert(atom.symbol()), "{}", atom.symbol());
            for alias in atom.aliases() {
                assert!(print.insert(alias), "{alias}");
            }
            if let Some(code) = atom.ucum() {
                assert!(ucum.insert(code), "{code}");
                assert_eq!(UnitAtom::from_ucum(code), Some(atom));
            }
            assert_eq!(UnitAtom::from_symbol(atom.symbol()), Some(atom));
            let json = serde_json::to_string(&atom).unwrap();
            assert_eq!(serde_json::from_str::<UnitAtom>(&json).unwrap(), atom);
        }
    }

    #[test]
    fn factors_and_dimensions_are_the_definitions() {
        let foot = UnitAtom::from_symbol("ft").unwrap();
        assert_eq!(foot.factor().to_string(), "0.3048");
        assert_eq!(foot.dimension(), Dimension::base(BaseDimension::Length));
        let gram = UnitAtom::from_ucum("g").unwrap();
        assert_eq!(gram.factor().power_of_ten(), -3);
        let celsius = UnitAtom::from_symbol("℃").unwrap();
        assert_eq!(celsius.ucum(), Some("Cel"));
        assert_eq!(celsius.offset().unwrap().to_string(), "5463/20");
        let degree = UnitAtom::from_symbol("°").unwrap();
        assert_eq!(degree.factor().power_of_pi(), 1);
        let psi = UnitAtom::from_symbol("psi").unwrap();
        assert!((psi.factor().to_f64() - 6894.757293168361).abs() < 1e-9);
        let horsepower = UnitAtom::from_symbol("hp").unwrap();
        assert!((horsepower.factor().to_f64() - 745.6998715822702).abs() < 1e-9);
    }
}
