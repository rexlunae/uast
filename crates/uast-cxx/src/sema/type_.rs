use std::rc::Rc;

use super::{Arg, Builtin, EntityId, TypeId};
use crate::syntax::Tokens;

/// A type, sugar included: the names it was written with, as well as what
/// it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    Builtin(Builtin),
    Qualified {
        inner: TypeId,
        constant: bool,
        volatile: bool,
    },
    Pointer(TypeId),
    LValueReference(TypeId),
    RValueReference(TypeId),
    MemberPointer {
        class: TypeId,
        pointee: TypeId,
    },
    ConstantArray {
        element: TypeId,
        size: u64,
    },
    IncompleteArray(TypeId),
    /// An array whose size depends on a template's parameters.
    DependentArray {
        element: TypeId,
        size: Tokens,
    },
    /// A class: its first declaration, or the specialization.
    Record(EntityId),
    Enum(EntityId),
    /// A typedef or alias's name.
    Typedef {
        declaration: EntityId,
        underlying: TypeId,
    },
    /// A name with the qualifier it was written with (`base::Foo`).
    Elaborated {
        qualifier: Rc<str>,
        named: TypeId,
    },
    /// `X<args>` as written. `aliased` is the class it names, or an alias
    /// template's type; none while it depends on template parameters.
    Specialization {
        template: EntityId,
        arguments: Rc<[Arg]>,
        aliased: Option<TypeId>,
    },
    /// A template's type parameter.
    Parameter(EntityId),
    /// A type parameter's value in a made specialization.
    Substituted {
        parameter: EntityId,
        replacement: TypeId,
    },
    /// `typename T::name` and the like, not known until `T` is.
    DependentName {
        qualifier: TypeId,
        name: Rc<str>,
        arguments: Option<Rc<[Arg]>>,
    },
    /// A type not worked out (`decltype(...)`), spelled as written.
    Unknown(Rc<str>),
    /// `decltype(e)` of an expression that depends on template
    /// parameters, spelled as written.
    Decltype(Rc<str>),
    Function {
        result: TypeId,
        parameters: Rc<[TypeId]>,
        variadic: bool,
    },
    Atomic(TypeId),
    /// What a braced list passed as an argument gives, before the
    /// parameter it initializes is chosen: its items' types and value
    /// categories. No object has this type.
    InitList(Rc<[(TypeId, super::Category)]>),
    /// What naming a function, or functions overloaded, gives as an
    /// argument, before the parameter it initializes chooses one of them:
    /// the candidates. No object has this type.
    Overloaded(Rc<[EntityId]>),
    Vector {
        element: TypeId,
        bytes: u64,
    },
}
