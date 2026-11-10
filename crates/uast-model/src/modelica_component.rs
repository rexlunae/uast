//! A component a Modelica class declares.

use serde::{Deserialize, Serialize};
use uast_core::{Causality, NodeId, Variability};

use crate::FlowPrefix;

/// One component declaration: `parameter Real R(unit="Ohm") = 1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelicaComponent {
    pub offset: u64,
    /// The full name of the class that declares it.
    pub class: String,
    pub name: String,
    /// Its type, as written: `Real`, `Modelica.Units.SI.Voltage`.
    pub type_name: String,
    /// `input` or `output`, or `parameter`; `None` when no prefix says.
    pub causality: Option<Causality>,
    /// `constant`, `parameter` (fixed) or `discrete`; `None` when no prefix says.
    pub variability: Option<Variability>,
    pub flow: Option<FlowPrefix>,
    /// The `unit` its modification gives, or that its type, when the file
    /// defines that type, gives.
    pub unit: Option<String>,
    /// Whether it is a variable: of a predefined type (`Real`, `Integer`,
    /// `Boolean`, `String`) or of a type the file defines. Its node is a
    /// `Variable` if so, a `Component` if not.
    pub variable: bool,
    pub node: NodeId,
}
