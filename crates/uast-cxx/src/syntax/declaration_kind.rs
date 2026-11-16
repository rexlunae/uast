use super::{
    Access, Base, Declaration, Declarator, Enumerator, Name, RecordKind, Specifiers,
    TemplateParameter, Tokens, TypeName, UsingDeclarator,
};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum DeclarationKind {
    Namespace {
        name: Option<Rc<str>>,
        inline: bool,
        body: Vec<Declaration>,
    },
    /// `extern "C" { ... }` or `extern "C" declaration`.
    Linkage {
        language: super::LinkageLanguage,
        body: Vec<Declaration>,
    },
    /// `template <...> declaration`; `template <>` (no parameters) for an
    /// explicit specialization.
    Template {
        parameters: Vec<TemplateParameter>,
        requires: Option<Tokens>,
        declaration: Box<Declaration>,
    },
    /// `template class X<int>;`, `extern template ...;`.
    Instantiation {
        extern_: bool,
        declaration: Box<Declaration>,
    },
    Record {
        kind: RecordKind,
        /// The name, a template-id for a specialization; none for an
        /// unnamed record.
        name: Option<Name>,
        bases: Vec<Base>,
        /// None when it is only declared.
        members: Option<Vec<Declaration>>,
        final_: bool,
    },
    Enum {
        scoped: bool,
        name: Option<Name>,
        underlying: Option<TypeName>,
        enumerators: Option<Vec<Enumerator>>,
    },
    /// `using A = T;`
    Alias {
        name: Rc<str>,
        ty: TypeName,
    },
    /// `using std::swap;`, `using Base::Base;`, `using A::f, B::g;`
    Using(Vec<UsingDeclarator>),
    UsingDirective {
        name: Name,
    },
    UsingEnum {
        name: Name,
    },
    /// `namespace a = b::c;`
    NamespaceAlias {
        name: Rc<str>,
        target: Name,
    },
    /// Variables, functions, typedefs, fields: what the specifiers and
    /// each declarator say.
    Simple {
        specifiers: Specifiers,
        /// The type the specifiers give, which each declarator builds on.
        ty: TypeName,
        declarators: Vec<Declarator>,
    },
    StaticAssert(Tokens),
    /// `public:` and the like, between a class's members.
    Access(Access),
    /// `friend class X;`, `friend struct Y<T>;`
    Friend(Box<Declaration>),
    Concept {
        name: Rc<str>,
        constraint: Tokens,
    },
    /// A deduction guide: `X(int) -> X<int>;`, for the class template
    /// `template`, as a function type whose result is the guide's type.
    DeductionGuide {
        template: Rc<str>,
        ty: TypeName,
        at: usize,
    },
    /// `#pragma pack(...)`: its tokens after `pack`.
    Pack(Tokens),
    /// `asm("...");`
    Asm(Tokens),
    Empty,
}
