//! A translation unit read with its meaning, as a compiler's front end
//! reads it: what each declaration declares, what the names it uses name,
//! types and their canonical forms, class templates specialized for their
//! arguments, constant expressions' values and classes' layouts.

mod alias;
mod arg;
mod builder;
mod builtin;
mod canonical;
mod category;
mod class_deduction;
mod closures;
mod constraints;
mod context;
mod deduced_return;
mod entity;
mod entity_id;
mod entity_kind;
mod enumeration;
mod env;
mod eval;
mod eval_error;
mod evaluator;
mod field;
mod flow;
mod fold;
mod fold_operator;
mod found;
mod function;
mod function_kind;
mod inherited_constructors;
mod instantiate;
mod interpreter;
mod layout;
mod local_constant;
mod lookup;
mod normal;
mod object;
mod object_id;
mod objects;
mod operand;
mod operator_candidates;
mod out_of_class;
mod overloaded;
mod parameter_kind;
mod print;
mod record;
mod record_layout;
mod record_parts;
mod requires_expression;
mod resolve;
mod scope_table;
#[allow(clippy::module_inception)]
mod sema;
mod source_position;
mod specializations;
mod subsumption;
mod template_parameter;
mod traits;
mod type_;
mod type_id;
mod typer;
mod value;
mod variable;

pub use alias::Alias;
pub use arg::Arg;
pub(crate) use builder::{Builder, inherits_constructors};
pub use builtin::Builtin;
pub use category::Category;
pub use context::Context;
pub use entity::Entity;
pub use entity_id::EntityId;
pub use entity_kind::EntityKind;
pub use enumeration::Enumeration;
pub use env::Env;
pub use eval_error::EvalError;
pub(crate) use evaluator::{Evaluator, character, number};
pub use field::Field;
pub(crate) use flow::Flow;
pub(crate) use fold::Fold;
pub(crate) use fold_operator::FoldOperator;
pub use found::Found;
pub use function::Function;
pub use function_kind::FunctionKind;
pub(crate) use instantiate::convert_value;
pub use layout::Layout;
pub use object::Object;
pub use object_id::ObjectId;
pub(crate) use operand::Operand;
pub use parameter_kind::ParameterKind;
pub use record::Record;
pub(crate) use record_parts::RecordParts;
pub use scope_table::ScopeTable;
pub use sema::Sema;
pub use specializations::Specializations;
pub use template_parameter::TemplateParameter;
pub use type_::Type;
pub use type_id::TypeId;
pub use value::Value;
pub use variable::Variable;

#[cfg(test)]
mod tests;

/// The local naming a function parameter pack's element count, by the
/// pack's name: not a name the source can write.
pub(crate) fn pack_local(name: &str) -> std::rc::Rc<str> {
    format!("{name}...").into()
}

/// The local naming element `k` of the function parameter pack `name`.
pub(crate) fn pack_element(name: &str, k: usize) -> std::rc::Rc<str> {
    format!("{name}...{k}").into()
}
