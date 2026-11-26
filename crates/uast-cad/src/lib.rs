//! Exact CAD and BIM exchange files as trees in the `cad` dialect: STEP
//! (ISO 10303-21, the format of AP203, AP214, AP242 and IFC files) with
//! every instance reference resolved to the node it names, and IGES read by
//! its fixed-format sections.

mod cad_error;
mod cad_issue;
mod iges_document;
mod iges_entry;
mod iges_global;
mod iges_line;
mod iges_parameters;
mod iges_parser;
mod iges_pending_entry;
mod iges_reader;
mod iges_section;
mod iges_version;
mod parameter;
mod plan;
mod plan_frame;
mod planned_node;
mod step_document;
mod step_header;
mod step_header_entity;
mod step_instance;
mod step_lexeme;
mod step_lexeme_kind;
mod step_lexer;
mod step_parser;
mod step_reader;
mod step_schema;
mod step_string;
#[cfg(test)]
mod tests;

pub use cad_error::CadError;
pub use cad_issue::CadIssue;
pub use iges_document::IgesDocument;
pub use iges_entry::IgesEntry;
pub use iges_global::IgesGlobal;
pub use iges_parser::IgesParser;
pub use iges_section::IgesSection;
pub use iges_version::IgesVersion;
pub use step_document::StepDocument;
pub use step_header::StepHeader;
pub use step_header_entity::StepHeaderEntity;
pub use step_instance::StepInstance;
pub use step_parser::StepParser;
pub use step_schema::StepSchema;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
