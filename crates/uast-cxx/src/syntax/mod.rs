//! The declarations of a C++ translation unit as written: what the parser
//! gives. Expressions are kept as the tokens they span, for whoever needs
//! their values to read them.

use std::ops::Range;

/// A range of the unit's tokens.
pub type Tokens = Range<usize>;

mod access;
mod assign_operator;
mod attribute;
mod base;
mod binary_operator;
mod declaration;
mod declaration_kind;
mod declarator;
mod definition;
mod enumerator;
mod function_type;
mod lambda;
mod linkage_language;
mod name;
mod name_part;
mod operator;
mod parameter;
mod qualifiers;
mod record_kind;
mod ref_qualifier;
mod specifiers;
mod template_argument;
mod template_parameter;
mod type_name;
mod unqualified_name;
mod using_declarator;
mod virt_specifier;

pub use access::Access;
pub use assign_operator::AssignOperator;
pub use attribute::Attribute;
pub use base::Base;
pub use binary_operator::BinaryOperator;
pub use declaration::Declaration;
pub use declaration_kind::DeclarationKind;
pub use declarator::Declarator;
pub use definition::Definition;
pub use enumerator::Enumerator;
pub use function_type::FunctionType;
pub use lambda::Lambda;
pub use linkage_language::LinkageLanguage;
pub use name::Name;
pub use name_part::NamePart;
pub use operator::Operator;
pub use parameter::Parameter;
pub use qualifiers::Qualifiers;
pub use record_kind::RecordKind;
pub use ref_qualifier::RefQualifier;
pub use specifiers::Specifiers;
pub use template_argument::TemplateArgument;
pub use template_parameter::TemplateParameter;
pub use type_name::TypeName;
pub use unqualified_name::UnqualifiedName;
pub use using_declarator::UsingDeclarator;
pub use virt_specifier::VirtSpecifier;
