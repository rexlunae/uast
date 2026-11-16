//! The declaration of a bridge between two languages: what each side
//! defines that the other calls, and the types both know.
//!
//! A bridge is written once, in one of the two languages (a
//! `#[cxx::bridge]` module in Rust, for Rust and C++). Tools that
//! compile each side apart generate glue from it: a header for the other
//! language and code that forwards each call. Here both sides are lowered
//! into this layer, so no glue stands between them: a call of a bridge's
//! function is a call of the function the defining side lowered, found by
//! the names the bridge gives it on each side.
mod bridge_declaration;
mod bridge_derive;
mod bridge_enumeration;
mod bridge_field;
mod bridge_function;
mod bridge_include;
mod bridge_item;
mod bridge_name;
mod bridge_opaque;
mod bridge_parameter;
mod bridge_receiver;
mod bridge_record;
mod bridge_side;
mod bridge_target;
mod bridge_type;
mod bridge_variant;

pub use bridge_declaration::Bridge;
pub use bridge_derive::BridgeDerive;
pub use bridge_enumeration::BridgeEnumeration;
pub use bridge_field::BridgeField;
pub use bridge_function::BridgeFunction;
pub use bridge_include::BridgeInclude;
pub use bridge_item::BridgeItem;
pub use bridge_name::BridgeName;
pub use bridge_opaque::BridgeOpaque;
pub use bridge_parameter::BridgeParameter;
pub use bridge_receiver::BridgeReceiver;
pub use bridge_record::BridgeRecord;
pub use bridge_side::BridgeSide;
pub use bridge_target::BridgeTarget;
pub use bridge_type::BridgeType;
pub use bridge_variant::BridgeVariant;
