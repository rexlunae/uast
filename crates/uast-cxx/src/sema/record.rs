use std::rc::Rc;

use super::{Arg, EntityId, Env};
use crate::syntax::{Base, RecordKind, TemplateArgument};

/// A class, struct or union declaration: a class template, a partial or
/// explicit specialization, or a specialization made from a template.
#[derive(Debug, Clone)]
pub struct Record {
    pub kind: RecordKind,
    /// Its bases as written (in its pattern, for a made specialization).
    pub bases: Rc<[Base]>,
    /// Whether this declaration defines it.
    pub defined: bool,
    /// The largest alignment `#pragma pack` allowed its members where it
    /// was defined, in bytes.
    pub pack: Option<u64>,
    /// A template's parameters: a class template's, or a partial
    /// specialization's.
    pub parameters: Option<Vec<EntityId>>,
    /// A partial or explicit specialization's arguments as written.
    pub written_arguments: Option<Rc<[TemplateArgument]>>,
    /// For a specialization, the class template it specializes (its first
    /// declaration).
    pub template: Option<EntityId>,
    /// For a specialization, its arguments, once known.
    pub arguments: Option<Rc<[Arg]>>,
    /// For a specialization made from a template: the definition it was
    /// made from (the template's or a partial specialization's), the
    /// parameters' values, and whether its members have been made.
    pub instance_of: Option<EntityId>,
    pub env: Option<Rc<Env>>,
    pub instantiated: bool,
    /// The first declaration of the class, which names it.
    pub first: EntityId,
    /// Whether it is declared `final`.
    pub final_: bool,
    /// Friend function declarations made in the class without a body:
    /// namespace-scope functions argument-dependent lookup finds, until a
    /// namespace-scope declaration defines them.
    pub friend_declarations: Vec<EntityId>,
}
