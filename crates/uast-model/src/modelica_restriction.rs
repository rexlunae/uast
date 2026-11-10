//! What kind of class a Modelica class is.

use serde::{Deserialize, Serialize};
use uast_core::{ModelNode, NodeType};

/// The specialized class a Modelica class definition declares (Modelica
/// 3.6 §4.7). `pure` and `impure` functions are both [`Self::Function`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModelicaRestriction {
    Class,
    Model,
    Record,
    OperatorRecord,
    Block,
    Connector,
    ExpandableConnector,
    Type,
    Package,
    Function,
    OperatorFunction,
    Operator,
}

impl ModelicaRestriction {
    /// The keywords that declare it, as one name: `expandable connector`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Model => "model",
            Self::Record => "record",
            Self::OperatorRecord => "operator record",
            Self::Block => "block",
            Self::Connector => "connector",
            Self::ExpandableConnector => "expandable connector",
            Self::Type => "type",
            Self::Package => "package",
            Self::Function => "function",
            Self::OperatorFunction => "operator function",
            Self::Operator => "operator",
        }
    }

    /// The node type a class of this kind is: a package is a module, a
    /// connector a port, a type a type definition, and every other class,
    /// functions among them, a model.
    pub fn node_type(self) -> NodeType {
        match self {
            Self::Package => NodeType::MODULE,
            Self::Connector | Self::ExpandableConnector => ModelNode::Port.node_type(),
            Self::Type => ModelNode::TypeDefinition.node_type(),
            _ => ModelNode::Model.node_type(),
        }
    }
}
