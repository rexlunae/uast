use crate::TypeId;
use serde::{Deserialize, Serialize};

/// A function a frontend states to be a method written out
/// ([`Claims::dispatchers`](crate::Claims::dispatchers)): it reads
/// which record its first argument is the address of and calls the
/// function that is the method for that record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dispatcher {
    /// What its first argument is the address of: an
    /// [`Interface`](crate::TypeDefinition::Interface), of which it is
    /// then a method; or one record that says which it is
    /// ([`Claims::tagged`](crate::Claims::tagged)), whose own function
    /// it then calls.
    pub of: TypeId,
    /// What the method is called in the interface.
    pub method: String,
}
