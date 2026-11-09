use serde::{Deserialize, Serialize};

/// The syntax a unit is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitNotation {
    /// The Unified Code for Units of Measure, case-sensitive form: ASCII,
    /// `.` multiplies, `/` divides left to right, exponents are trailing
    /// integers (`kg.m/s2`, `[degF]`, `10*3/uL`). The grammar named `code:ucum`.
    Ucum,
    /// The notation of the SI Brochure and of ordinary prose: `·`, `⋅`, `×`,
    /// `*`, `.` or a space multiply, exponents are superscripts, `^n` or
    /// trailing integers (`kg·m/s²`, `m s^-1`, `km/h`). A product after `/`
    /// must be parenthesized, because `J/kg·K` is read both ways in practice.
    /// UCUM codes are accepted as symbols.
    Print,
}
