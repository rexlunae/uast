//! The model dialect: equation-based models — their components, typed
//! variables, units, equations and connections — whatever format wrote them.

mod causality;
mod initial;
mod model_node;
mod variability;

pub use causality::Causality;
pub use initial::Initial;
pub use model_node::ModelNode;
pub use variability::Variability;
