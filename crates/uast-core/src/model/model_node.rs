//! The node vocabulary of the model dialect.

use crate::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of an equation-based or rigid-body model.
///
/// FMI, Modelica, SBML and CellML differ in syntax and agree in shape: a
/// model has components, components have typed variables with units, a
/// causality and a variability, equations relate the variables, and
/// connections join ports. A tree's root names the format in its `language`
/// (`code:fmi@3.0`); the kinds never do. URDF, SDFormat and MJCF describe
/// rigid bodies joined by joints in the same dialect.
///
/// A model read from XML keeps its XML: each kind re-types the element that
/// states it, which keeps its tags, attributes and text as children, so the
/// tree is as lossless as the XML tree it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModelNode {
    /// One model: an FMU's model description, a Modelica class, an SBML or CellML model.
    Model,
    /// A part of a model: a sub-model, a compartment, a Modelica component.
    Component,
    /// A typed variable, carrying `name` and, where the format states them, `causality`, `variability`, `initial` and `unit`.
    Variable,
    /// A unit the format defines by name, carrying `name` and the `dimension` it has.
    UnitDefinition,
    /// A type the format defines for variables to declare, carrying `name`.
    TypeDefinition,
    /// An equation, rule or rate law: one embedded math subtree.
    Equation,
    /// A reaction, with its participants and rate.
    Reaction,
    /// One participant of a reaction, with its stoichiometry.
    Participant,
    /// A connection between two or more variables or ports.
    Connection,
    /// An interface a model exposes: a connector, a terminal.
    Port,
    /// A when-clause, an event, a clock.
    Event,
    /// A declared dependency of one variable on others: FMI's model structure.
    Dependency,
    /// A rigid body: a URDF or SDFormat link, an MJCF body. Carries `name`.
    Body,
    /// A joint between two bodies, carrying `name`, `kind` (a
    /// [`JointKind`](crate::JointKind) name), `parent`, `child` and
    /// `reference_ok`.
    Joint,
    /// A body's mass and moment of inertia, carrying `mass` in kilograms.
    Inertia,
    /// A shape a body is seen or collides as, carrying `kind` (a
    /// [`ShapeKind`](crate::ShapeKind) name) and `role`.
    Geometry,
    /// A named or placed coordinate frame: a pose, an origin, a site.
    Frame,
}

impl ModelNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 17] = [
        Self::Model,
        Self::Component,
        Self::Variable,
        Self::UnitDefinition,
        Self::TypeDefinition,
        Self::Equation,
        Self::Reaction,
        Self::Participant,
        Self::Connection,
        Self::Port,
        Self::Event,
        Self::Dependency,
        Self::Body,
        Self::Joint,
        Self::Inertia,
        Self::Geometry,
        Self::Frame,
    ];

    /// The spec name of this kind.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Model => "Model",
            Self::Component => "Component",
            Self::Variable => "Variable",
            Self::UnitDefinition => "UnitDefinition",
            Self::TypeDefinition => "TypeDefinition",
            Self::Equation => "Equation",
            Self::Reaction => "Reaction",
            Self::Participant => "Participant",
            Self::Connection => "Connection",
            Self::Port => "Port",
            Self::Event => "Event",
            Self::Dependency => "Dependency",
            Self::Body => "Body",
            Self::Joint => "Joint",
            Self::Inertia => "Inertia",
            Self::Geometry => "Geometry",
            Self::Frame => "Frame",
        }
    }

    /// The kind a spec name names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        NodeType::dialect(DialectId::MODEL, self as u8 + 1)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::MODEL {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.node_type().type_id == node_type.type_id)
    }
}

#[cfg(test)]
mod tests {
    use super::ModelNode;
    use crate::{Causality, DialectId, Initial, JointKind, NodeType, ShapeKind, Variability};

    #[test]
    fn kinds_round_trip_through_names_and_types() {
        for kind in ModelNode::ALL {
            assert_eq!(kind.node_type().dialect, DialectId::MODEL);
            assert_eq!(ModelNode::from_type(kind.node_type()), Some(kind));
            assert_eq!(ModelNode::from_name(kind.name()), Some(kind));
        }
        assert_eq!(ModelNode::Model.node_type().type_id, 0x01);
        assert_eq!(ModelNode::Dependency.node_type().type_id, 0x0C);
        assert_eq!(ModelNode::Frame.node_type().type_id, 0x11);
        assert_eq!(
            ModelNode::from_type(NodeType::dialect(DialectId::MESH, 0x01)),
            None
        );
    }

    #[test]
    fn fmi_names_round_trip() {
        for kind in Causality::ALL {
            assert_eq!(Causality::from_name(kind.name()), Some(kind));
        }
        for kind in Variability::ALL {
            assert_eq!(Variability::from_name(kind.name()), Some(kind));
        }
        for kind in Initial::ALL {
            assert_eq!(Initial::from_name(kind.name()), Some(kind));
        }
        assert_eq!(Causality::from_name("Parameter"), None);
        for kind in JointKind::ALL {
            assert_eq!(JointKind::from_name(kind.name()), Some(kind));
        }
        for kind in ShapeKind::ALL {
            assert_eq!(ShapeKind::from_name(kind.name()), Some(kind));
        }
        assert!(Variability::Constant < Variability::Continuous);
    }
}
