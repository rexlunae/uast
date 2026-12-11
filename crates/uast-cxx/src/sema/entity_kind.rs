use std::rc::Rc;

use super::{Alias, Enumeration, Field, Function, Record, TemplateParameter, Variable};
use crate::syntax::{Access, Name, Tokens, UsingDeclarator};

/// What an entity is.
#[derive(Debug, Clone)]
pub enum EntityKind {
    Unit,
    Namespace {
        inline: bool,
        /// The first declaration of the namespace, whose scope holds the
        /// members of all of them.
        first: super::EntityId,
    },
    /// `extern "C" { ... }` or `extern "C++" { ... }`.
    Linkage(crate::syntax::LinkageLanguage),
    Record(Box<Record>),
    Enumeration(Box<Enumeration>),
    Enumerator {
        value: Option<Tokens>,
        /// The enumerator before it, whose value plus one is its own when
        /// it has none written.
        previous: Option<super::EntityId>,
    },
    /// `typedef` or `using A = ...`, an alias template among them.
    Alias(Box<Alias>),
    Field(Box<Field>),
    Variable(Box<Variable>),
    Function(Box<Function>),
    TemplateParameter(Box<TemplateParameter>),
    Using(Rc<UsingDeclarator>),
    UsingDirective(Rc<Name>),
    UsingEnum(Rc<Name>),
    NamespaceAlias(Rc<Name>),
    StaticAssert(Tokens),
    Friend,
    Access(Access),
    Concept,
    /// A block scope opened while lowering a function body, holding
    /// block-local declarations such as elaborated tags.
    Block,
}
