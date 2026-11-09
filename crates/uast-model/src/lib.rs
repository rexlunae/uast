//! Equation-based models as trees in the `model` dialect: FMI 2.0 and 3.0
//! model descriptions.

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
#[cfg(test)]
mod tests;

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
