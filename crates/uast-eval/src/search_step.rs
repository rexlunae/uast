use crate::ModuleFinder;

/// What happens at one place in the ordered search for a module
/// ([`Host::search_step`](crate::Host::search_step)), where the host's
/// language lets a program put finders of its own among the host's.
#[derive(Debug, Clone)]
pub enum SearchStep {
    /// The host looks for the module itself
    /// ([`Host::import`](crate::Host::import)).
    Host,
    /// The module is the host's own, one the language itself has none of
    /// (a helper the host's library is written with): the host looks for
    /// it, and for whatever it imports while it loads, with no finder
    /// asked.
    Own,
    /// A finder the program supplied is asked.
    Program(ModuleFinder),
    /// Nothing is asked at this place; the search goes on to the next.
    Nothing,
}
