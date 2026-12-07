//! Models as trees in the `model` dialect: equation-based models (FMI 2.0
//! and 3.0 model descriptions, SBML Levels 2 and 3, CellML 1.0, 1.1 and
//! 2.0, and Modelica 3.x source to its class structure) and rigid-body
//! models (URDF, SDFormat and MJCF).

mod body_shape;
mod cellml_document;
mod cellml_error;
mod cellml_parser;
mod cellml_reader;
#[cfg(test)]
mod cellml_tests;
mod cellml_version;
mod defined_unit;
mod equation_kind;
mod flow_prefix;
mod fmi_attribute;
mod fmi_dependency_kind;
mod fmi_document;
mod fmi_error;
mod fmi_issue;
mod fmi_parser;
mod fmi_reader;
mod fmi_type;
mod fmi_type_definition;
mod fmi_unit;
mod fmi_variable;
mod fmi_version;
mod inertia_tensor;
mod mathml;
mod mjcf_angle;
mod mjcf_defaults;
mod mjcf_namespace;
mod mjcf_parser;
mod mjcf_reader;
mod model_equation;
mod model_issue;
mod model_variable;
mod modelica_bracket;
mod modelica_class;
mod modelica_clause;
mod modelica_component;
mod modelica_connection;
mod modelica_document;
mod modelica_error;
mod modelica_lexer;
mod modelica_nested_form;
mod modelica_parser;
mod modelica_plan;
mod modelica_plan_frame;
mod modelica_planned_node;
mod modelica_reader;
mod modelica_restriction;
mod modelica_section;
#[cfg(test)]
mod modelica_tests;
mod modelica_token;
mod modelica_token_kind;
mod participant_role;
mod rigid_body;
mod rigid_joint;
mod robot_document;
mod robot_error;
mod robot_format;
mod robot_support;
#[cfg(test)]
mod robot_tests;
mod sbml_document;
mod sbml_error;
mod sbml_parser;
mod sbml_reader;
mod sbml_target;
#[cfg(test)]
mod sbml_tests;
mod sdf_name_kind;
mod sdformat_parser;
mod sdformat_reader;
mod shape_role;
mod si_unit;
mod sid;
mod sid_kind;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
mod unit_progress;
mod urdf_parser;
mod urdf_reader;
mod variable_role;
mod xml_model;

pub use body_shape::BodyShape;
pub use cellml_document::CellmlDocument;
pub use cellml_error::CellmlError;
pub use cellml_parser::CellmlParser;
pub use cellml_version::CellmlVersion;
pub use defined_unit::DefinedUnit;
pub use equation_kind::EquationKind;
pub use flow_prefix::FlowPrefix;
pub use fmi_attribute::FmiAttribute;
pub use fmi_dependency_kind::FmiDependencyKind;
pub use fmi_document::FmiDocument;
pub use fmi_error::FmiError;
pub use fmi_issue::FmiIssue;
pub use fmi_parser::FmiParser;
pub use fmi_type::FmiType;
pub use fmi_type_definition::FmiTypeDefinition;
pub use fmi_unit::FmiUnit;
pub use fmi_variable::FmiVariable;
pub use fmi_version::FmiVersion;
pub use inertia_tensor::InertiaTensor;
pub use mjcf_parser::MjcfParser;
pub use model_equation::ModelEquation;
pub use model_issue::ModelIssue;
pub use model_variable::ModelVariable;
pub use modelica_class::ModelicaClass;
pub use modelica_component::ModelicaComponent;
pub use modelica_connection::ModelicaConnection;
pub use modelica_document::ModelicaDocument;
pub use modelica_error::ModelicaError;
pub use modelica_parser::ModelicaParser;
pub use modelica_restriction::ModelicaRestriction;
pub use rigid_body::RigidBody;
pub use rigid_joint::RigidJoint;
pub use robot_document::RobotDocument;
pub use robot_error::RobotError;
pub use robot_format::RobotFormat;
pub use sbml_document::SbmlDocument;
pub use sbml_error::SbmlError;
pub use sbml_parser::SbmlParser;
pub use sdformat_parser::SdformatParser;
pub use shape_role::ShapeRole;
pub use urdf_parser::UrdfParser;
pub use variable_role::VariableRole;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
