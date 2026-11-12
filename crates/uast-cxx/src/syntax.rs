//! The declarations of a C++ translation unit as written: what the parser
//! gives. Expressions are kept as the tokens they span, for whoever needs
//! their values to read them.

use std::ops::Range;
use std::rc::Rc;

/// A range of the unit's tokens.
pub type Tokens = Range<usize>;

/// An attribute, `[[ns::name(args)]]` or `__attribute__((name(args)))`.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    /// `clang` in `clang::annotate`; none for a plain or GNU name.
    pub namespace: Option<Rc<str>>,
    pub name: Rc<str>,
    /// The tokens between its parentheses, when it has them.
    pub arguments: Option<Tokens>,
}

/// One part of a qualified name: `vector<int>` in `std::vector<int>::size`.
#[derive(Debug, Clone, PartialEq)]
pub struct NamePart {
    pub name: UnqualifiedName,
    /// Template arguments, when the part is a template-id.
    pub arguments: Option<Vec<TemplateArgument>>,
    /// Whether `template` was written before it (`T::template rebind<U>`).
    pub template_keyword: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnqualifiedName {
    Identifier(Rc<str>),
    /// `operator+`, `operator()`, `operator new[]`: the operator's tokens.
    Operator(Rc<str>),
    /// `operator T`.
    Conversion(Box<TypeName>),
    /// `operator""_x`.
    Literal(Rc<str>),
    /// `~T`.
    Destructor(Rc<str>),
    /// `decltype(...)` as a nested-name-specifier.
    Decltype(Tokens),
}

/// A possibly qualified name.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    /// Whether it starts with `::`.
    pub global: bool,
    pub parts: Vec<NamePart>,
}

impl Name {
    pub fn last(&self) -> &NamePart {
        self.parts.last().expect("a name has a part")
    }

    pub fn identifier(&self) -> Option<&str> {
        match &self.last().name {
            UnqualifiedName::Identifier(i) => Some(i),
            _ => None,
        }
    }

    pub fn is_qualified(&self) -> bool {
        self.global || self.parts.len() > 1
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TemplateArgument {
    Type(TypeName),
    /// An expression; or a name that may be a type or a value until it is
    /// looked up.
    Expression(Tokens),
    /// Followed by `...`.
    Pack(Box<TemplateArgument>),
}

/// `const` and `volatile`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Qualifiers {
    pub constant: bool,
    pub volatile: bool,
}

/// A type as written.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeName {
    /// Built-in: the keywords, as written (`unsigned long long`).
    Builtin(Vec<Rc<str>>),
    Named(Name),
    /// `struct S`, `enum class E`, `typename T::type`.
    Elaborated(Rc<str>, Name),
    Decltype(Tokens),
    /// `auto` or `decltype(auto)`.
    Auto,
    /// A type the declaration defines in place: `struct { int a; } x;`.
    Defined(Box<Declaration>),
    Qualified(Qualifiers, Box<TypeName>),
    Pointer(Box<TypeName>),
    LvalueReference(Box<TypeName>),
    RvalueReference(Box<TypeName>),
    MemberPointer(Name, Box<TypeName>),
    Array(Box<TypeName>, Option<Tokens>),
    Function(Box<FunctionType>),
    /// `T...` in a parameter.
    Pack(Box<TypeName>),
    /// A compiler built-in that maps types (`__remove_reference_t(T)`,
    /// `__underlying_type(T)`): its name and arguments.
    Transform(Rc<str>, Tokens),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionType {
    pub result: TypeName,
    pub parameters: Vec<Parameter>,
    pub variadic: bool,
    pub qualifiers: Qualifiers,
    /// `&` or `&&` after the parameters.
    pub reference: Option<Rc<str>>,
    pub noexcept: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: Option<Rc<str>>,
    pub ty: TypeName,
    pub default: Option<Tokens>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TemplateParameter {
    /// `typename T = int`, `class... Ts`, or a constrained `C T`.
    Type {
        name: Option<Rc<str>>,
        pack: bool,
        default: Option<TypeName>,
        constraint: Option<Name>,
    },
    /// `int N = 3`, `auto V`.
    Value {
        name: Option<Rc<str>>,
        ty: TypeName,
        pack: bool,
        default: Option<Tokens>,
    },
    /// `template <class> class C`.
    Template {
        parameters: Vec<TemplateParameter>,
        name: Option<Rc<str>>,
        pack: bool,
        default: Option<Name>,
    },
}

impl TemplateParameter {
    pub fn name(&self) -> Option<&Rc<str>> {
        match self {
            Self::Type { name, .. } | Self::Value { name, .. } | Self::Template { name, .. } => {
                name.as_ref()
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordKind {
    Class,
    Struct,
    Union,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Public,
    Protected,
    Private,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    pub name: Name,
    pub access: Option<Access>,
    pub virtual_: bool,
    pub pack: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Enumerator {
    pub name: Rc<str>,
    pub value: Option<Tokens>,
    pub attributes: Vec<Attribute>,
    pub at: usize,
}

/// How a declared function ends: `= 0`, `= default`, `= delete`, a body.
#[derive(Debug, Clone, PartialEq)]
pub enum Definition {
    None,
    Pure,
    Default,
    Delete,
    /// The body's tokens, braces included (with a function-try-block's
    /// handlers, and a constructor's initializers before it).
    Body(Tokens),
}

/// `static`, `inline`, `virtual` and the like.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Specifiers {
    pub typedef: bool,
    pub friend: bool,
    pub static_: bool,
    pub extern_: bool,
    pub inline: bool,
    pub virtual_: bool,
    pub explicit: bool,
    pub constexpr: bool,
    pub consteval: bool,
    pub constinit: bool,
    pub mutable: bool,
    pub thread_local: bool,
}

/// One name a simple declaration declares, with its type and what follows.
#[derive(Debug, Clone, PartialEq)]
pub struct Declarator {
    /// None for an abstract declarator (an unnamed bit-field or parameter).
    pub name: Option<Name>,
    pub ty: TypeName,
    pub attributes: Vec<Attribute>,
    pub bit_width: Option<Tokens>,
    pub initializer: Option<Tokens>,
    pub definition: Definition,
    /// `override` or `final` after a member function's parameters.
    pub virt_specifiers: Vec<Rc<str>>,
    pub at: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeclarationKind {
    Namespace {
        name: Option<Rc<str>>,
        inline: bool,
        body: Vec<Declaration>,
    },
    /// `extern "C" { ... }` or `extern "C" declaration`.
    Linkage {
        language: Rc<str>,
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
    /// `using std::swap;`, `using Base::Base;`
    Using {
        name: Name,
        typename: bool,
    },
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
    /// A deduction guide: `X(int) -> X<int>;`
    DeductionGuide(Tokens),
    /// `#pragma pack(...)`: its tokens after `pack`.
    Pack(Tokens),
    /// `asm("...");`
    Asm(Tokens),
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub kind: DeclarationKind,
    pub attributes: Vec<Attribute>,
    /// Its first token.
    pub at: usize,
}
