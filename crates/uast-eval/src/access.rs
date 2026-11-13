/// What a program does with an element of a container or a member of a
/// value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// `container[index]`, `value.member`.
    Read,
    /// `container[index] = element`, `value.member = other`.
    Set,
    /// `del container[index]`, `del value.member`.
    Remove,
}
