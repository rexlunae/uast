//! What a host keeps with an object where the program does not reach.

use crate::Value;
use std::any::Any;

/// What a host keeps with an object ([`Object::host_state`]) where the
/// program does not reach: no field, so no attribute, nothing the
/// object's class or a class deriving from it can name, and nothing that
/// is saved or copied with the object as its fields are. The host sets
/// it once and knows what it is. Each object owns its own, which no other
/// object holds, so emptying it with that object empties nothing another
/// object still has.
///
/// The collector follows what it holds as it follows the object's
/// fields, and empties it with them when the object is in a cycle that
/// nothing else reaches.
///
/// [`Object::host_state`]: crate::Object::host_state
pub trait HostState: Any {
    /// Itself, for the host to know it again.
    fn as_any(&self) -> &dyn Any;

    /// Gives `out` each value it holds.
    fn values(&self, out: &mut dyn FnMut(&Value));

    /// Lets go of the values it holds; one borrowed for changing now is
    /// left as it is.
    fn clear(&self);
}
