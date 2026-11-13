/// How the fields of a format string that name no keyword find their
/// argument: each by its place (`{}`) or each by a number of its own
/// (`{0}`), and never both in one string.
pub(crate) enum Numbering {
    Unset,
    Automatic(usize),
    Manual,
}

impl Numbering {
    /// The argument a field with no number stands for: the next one.
    pub(crate) fn next(&mut self) -> Result<usize, &'static str> {
        match self {
            Numbering::Manual => {
                Err("cannot switch from manual field specification to automatic field numbering")
            }
            Numbering::Unset => {
                *self = Numbering::Automatic(1);
                Ok(0)
            }
            Numbering::Automatic(next) => {
                *next += 1;
                Ok(*next - 1)
            }
        }
    }

    /// Notes a field that gives its own number.
    pub(crate) fn numbered(&mut self) -> Result<(), &'static str> {
        match self {
            Numbering::Automatic(_) => {
                Err("cannot switch from automatic field numbering to manual field specification")
            }
            Numbering::Unset | Numbering::Manual => {
                *self = Numbering::Manual;
                Ok(())
            }
        }
    }
}
