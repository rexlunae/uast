/// What an initializer item names: a member of a struct or union, or an
/// element of an array.
pub(crate) enum Designator {
    Member(String),
    Index(u64),
}
