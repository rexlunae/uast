/// How many values an argparse argument takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Nargs {
    /// Not given: one value, stored bare.
    Single,
    /// `?`: zero or one.
    Optional,
    /// `*`: any number.
    Any,
    /// `+`: at least one.
    Some,
    /// `...`: everything left.
    Rest,
    /// A count, stored as a list.
    Exactly(usize),
}
