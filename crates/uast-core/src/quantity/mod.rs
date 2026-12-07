//! Physical quantities: dimensions, units, and values with units.
//!
//! A number in a physical model means nothing without its unit, and a unit
//! is a closed vocabulary with defined meaning, so both are types here. The
//! catalog of [`UnitAtom`]s covers the SI, the units accepted for use with it,
//! common CGS and other non-SI units, and US customary and imperial units;
//! every conversion factor is exact ([`Factor`]).
//!
//! Two notations are read: UCUM (`kg.m/s2`), the grammar named `code:ucum`,
//! and the print notation of the SI Brochure (`kg·m/s²`).

mod base_dimension;
mod dimension;
mod factor;
mod length_unit;
mod prefix;
#[allow(clippy::module_inception)]
mod quantity;
mod unit;
mod unit_atom;
mod unit_catalog;
mod unit_error;
mod unit_notation;
mod unit_parser;
mod unit_term;
#[cfg(test)]
mod unit_tests;

pub use base_dimension::BaseDimension;
pub use dimension::Dimension;
pub use factor::Factor;
pub use length_unit::LengthUnit;
pub use prefix::Prefix;
pub use quantity::Quantity;
pub use unit::Unit;
pub use unit_atom::UnitAtom;
pub use unit_error::UnitError;
pub use unit_notation::UnitNotation;
pub use unit_term::UnitTerm;
