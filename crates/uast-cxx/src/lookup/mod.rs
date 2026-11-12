//! What the parser knows of the names declared so far: enough to tell a
//! type from a value and a template's `<` from less-than, as C++ needs.

mod meaning;
mod scope;
mod scope_id;
mod scope_kind;
mod scopes;
mod template_kind;

pub use meaning::Meaning;
pub use scope::Scope;
pub use scope_id::ScopeId;
pub use scope_kind::ScopeKind;
pub use scopes::Scopes;
pub use template_kind::TemplateKind;
