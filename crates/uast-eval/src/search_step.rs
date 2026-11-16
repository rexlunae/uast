use crate::ModuleFinder;

/// What happens at one place in the ordered search for a module
/// ([`Host::search_step`](crate::Host::search_step)), where the host's
/// language lets a program put finders of its own among the host's.
#[derive(Debug, Clone)]
pub enum SearchStep {
    /// The host looks for the module itself
    /// ([`Host::import`](crate::Host::import)).
    Host,
    /// A finder the program supplied is asked.
    Program(ModuleFinder),
    /// Nothing is asked at this place; the search goes on to the next.
    Nothing,
}
