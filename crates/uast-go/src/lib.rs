//! Go as a uast language.
//!
//! A file is read into a lossless tree ([`parse`]) and lowered into the
//! static semantic IR of `uast-semantic` ([`lower`]).

mod constant_info;
mod constant_value;
mod error;
mod field_definition;
mod field_parser;
mod function_signature;
mod go_type;
mod interface_definition;
mod interface_method_definition;
mod interface_slot;
mod intrinsic;
mod kind_mapper;
mod literals;
mod lower;
mod lower_call;
mod lower_composite;
mod lower_declarations;
mod lower_expr;
mod lower_flow;
mod lower_helpers;
mod lower_map;
mod lower_optional;
mod lower_stmt;
mod lowered_expression;
mod lowerer;
mod method_definition;
mod node_support;
mod numeric_literals;
mod package_index;
mod parameter_parser;
mod struct_definition;
mod syntax;
mod type_parser;
pub use error::Error;
pub use go_type::GoType;
pub use kind_mapper::{GoKindMapper, language};
pub use lower::{lower, lower_in_package, lower_source};
pub use package_index::{PackageIndex, scan_package};
pub use syntax::{LANGUAGE, parse};

pub(crate) use constant_info::ConstantInfo;
pub(crate) use constant_value::ConstantValue;
pub(crate) use field_definition::FieldDefinition;
pub(crate) use function_signature::FunctionSignature;
pub(crate) use interface_definition::InterfaceDefinition;
pub(crate) use interface_method_definition::InterfaceMethodDefinition;
pub(crate) use interface_slot::InterfaceSlot;
pub(crate) use lowered_expression::LoweredExpression;
pub(crate) use lowerer::Lowerer;
mod sync_type;
mod type_table;
mod variable_info;
pub(crate) use method_definition::MethodDefinition;
pub(crate) use struct_definition::StructDefinition;
pub(crate) use sync_type::SyncType;
pub(crate) use type_table::TypeTable;
pub(crate) use variable_info::VariableInfo;
