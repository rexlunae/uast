/// What a program the [`Environment`](crate::Environment) runs reads from
/// its standard input.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum RunInput {
    /// Nothing: its input is at its end from the start.
    #[default]
    Nothing,
    /// These bytes, then the end.
    Given(Vec<u8>),
    /// What the program that runs it has not read of its own input, as a
    /// program that takes another's place (`exec`) reads on from where
    /// that one stopped.
    Inherited,
}

impl From<Option<Vec<u8>>> for RunInput {
    fn from(input: Option<Vec<u8>>) -> Self {
        input.map_or(Self::Nothing, Self::Given)
    }
}
