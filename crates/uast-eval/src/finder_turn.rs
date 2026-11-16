/// When the program's own module finders are asked for a module, against
/// the host's own search for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinderTurn {
    /// Ahead of the host: a finder asked now is given the module's name
    /// before the host looks for it.
    BeforeHost,
    /// After the host found no module of the name.
    AfterHost,
}
