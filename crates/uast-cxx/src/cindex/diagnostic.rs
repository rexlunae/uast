use super::Location;

/// A problem met reading the unit, with libclang's severity: 3 for an
/// error, 4 for a fatal one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: u32,
    pub message: String,
    pub location: Option<Location>,
}
