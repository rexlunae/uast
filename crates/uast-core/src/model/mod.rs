//! The model dialect: equation-based models — their components, typed
//! variables, units, equations and connections — and rigid-body models —
//! their bodies, joints, inertia and geometry — whatever format wrote them.

mod causality;
mod initial;
mod joint_kind;
mod model_node;
mod shape_kind;
mod variability;

pub use causality::Causality;
pub use initial::Initial;
pub use joint_kind::JointKind;
pub use model_node::ModelNode;
pub use shape_kind::ShapeKind;
pub use variability::Variability;
