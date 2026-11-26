/// A number a text wrote: its value, and how much of that value the text
/// stated.
///
/// A pipeline that carried `3775.56` as a string could only hand it on, which
/// is how Spanish came to receive `3775.56` where it writes `3775,56`. Holding
/// the value apart from its spelling is what lets a number cross from one
/// language to another the way its meaning does and its spelling does not.
///
/// Two facts are kept beside the value, because a number is not written back
/// exactly as its value alone would be written. Japanese writes
/// `3775.56` with no grouping and `3,776.24` with it; both are values whose
/// spelling a translation should not silently change, so a number that the
/// source wrote in its own language's format is written the target's way
/// ([`Number::grouped`]), and one written without grouping stays ungrouped.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Number {
    /// The value as digits: an optional `-`, the whole part, an optional point
    /// and the fraction. No grouping, no local separator.
    pub value: Value,
    /// How many digits the fraction holds, including trailing zeros, which are
    /// part of what the source said. `3775.50` has two.
    pub fraction_digits: usize,
    /// Whether the source grouped its digits, so the target may group them
    /// too. A source written without grouping is written without it.
    pub grouped: bool,
}

mod value;

pub use value::Value;

mod number_impl;

#[cfg(test)]
mod tests;
