//! A rule a model breaks without being unreadable.

use serde::{Deserialize, Serialize};

/// A rule an SBML, CellML, Modelica, URDF, SDFormat or MJCF model breaks. The model is still read, and the
/// node the issue is about carries a verdict where one applies. Offsets are
/// bytes from the start of the document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelIssue {
    /// A second thing with the same identifier: an SBML `SId`, a CellML
    /// component, or a variable within one component.
    DuplicateId { offset: u64, id: String },
    /// A unit is named that is neither predefined nor defined in scope.
    UndefinedUnit { offset: u64, unit: String },
    /// A CellML unit is defined, through its parts, in terms of itself.
    CyclicUnit { offset: u64, unit: String },
    /// A name that should name something in the model names nothing of the
    /// right kind: a species' compartment, a rule's variable, a reactant, a
    /// variable in an equation or a connection.
    DanglingReference { offset: u64, reference: String },
    /// An attribute holds a value the format does not allow there, such as
    /// a stoichiometry that is not a number.
    InvalidValue { offset: u64 },
    /// A quantity has more definitions than SBML allows: two assignment
    /// rules, a rate rule and an assignment rule, or an assignment rule and
    /// an initial assignment.
    MultipleDefinitions { offset: u64, variable: String },
    /// Something changes a quantity declared `constant`: a rule, an event
    /// assignment, or a reaction that consumes or produces a constant
    /// species that is not a boundary condition.
    ConstantChanged { offset: u64, variable: String },
    /// A body is the child of more than one joint, so the bodies do not
    /// form a tree.
    MultipleParents { offset: u64, body: String },
    /// Following parents from a body leads back to it.
    KinematicLoop { offset: u64, body: String },
    /// A URDF robot has more than one body with no parent; the offset is
    /// the second one's.
    MultipleRoots { offset: u64, body: String },
    /// A Modelica class whose `end` names another class; the offset is
    /// the name after `end`.
    MismatchedEnd {
        offset: u64,
        expected: String,
        found: String,
    },
}

impl ModelIssue {
    /// Where in the document the issue is, in bytes.
    pub fn offset(&self) -> u64 {
        match self {
            Self::DuplicateId { offset, .. }
            | Self::UndefinedUnit { offset, .. }
            | Self::CyclicUnit { offset, .. }
            | Self::DanglingReference { offset, .. }
            | Self::InvalidValue { offset }
            | Self::MultipleDefinitions { offset, .. }
            | Self::ConstantChanged { offset, .. }
            | Self::MultipleParents { offset, .. }
            | Self::KinematicLoop { offset, .. }
            | Self::MultipleRoots { offset, .. }
            | Self::MismatchedEnd { offset, .. } => *offset,
        }
    }
}
