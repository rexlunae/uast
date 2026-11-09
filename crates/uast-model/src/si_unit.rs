//! The units SBML and CellML name without defining them.

use uast_core::{Dimension, Unit};

/// The UCUM spelling of a unit SBML or CellML predefines, `metre` as `m`.
fn ucum(name: &str) -> Option<&'static str> {
    Some(match name {
        "ampere" => "A",
        "becquerel" => "Bq",
        "candela" => "cd",
        "celsius" => "Cel",
        "coulomb" => "C",
        "dimensionless" => "1",
        "farad" => "F",
        "gram" => "g",
        "gray" => "Gy",
        "henry" => "H",
        "hertz" => "Hz",
        "joule" => "J",
        "katal" => "kat",
        "kelvin" => "K",
        "kilogram" => "kg",
        "liter" | "litre" => "L",
        "lumen" => "lm",
        "lux" => "lx",
        "meter" | "metre" => "m",
        "mole" => "mol",
        "newton" => "N",
        "ohm" => "Ohm",
        "pascal" => "Pa",
        "radian" => "rad",
        "second" => "s",
        "siemens" => "S",
        "sievert" => "Sv",
        "steradian" => "sr",
        "tesla" => "T",
        "volt" => "V",
        "watt" => "W",
        "weber" => "Wb",
        _ => return None,
    })
}

/// The dimension of a unit CellML predefines, or `None` when it predefines
/// no unit of that name.
pub(crate) fn cellml(name: &str) -> Option<Dimension> {
    Unit::from_ucum(ucum(name)?).ok()?.dimension().ok()
}

/// The dimension of an SBML base unit kind, or `None` when SBML has no
/// such kind. `avogadro` and `item` count things, so they are
/// dimensionless.
pub(crate) fn sbml(name: &str) -> Option<Dimension> {
    match name {
        "avogadro" | "item" => Some(Dimension::default()),
        _ => cellml(name),
    }
}
