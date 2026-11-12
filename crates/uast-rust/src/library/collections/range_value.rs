use super::*;

/// A range: `start..end`, `start..=end`, `..end`, `start..`.
pub struct RangeValue {
    pub start: Value,
    pub end: Value,
    pub inclusive: bool,
}
