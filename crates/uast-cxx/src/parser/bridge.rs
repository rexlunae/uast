//! The items of a cxx bridge, declared where the C++ unit included the
//! header the bridge would have been generated as (`#pragma uast_bridge`,
//! see [`uast_preprocessor::BridgedInclude`]).
//!
//! Nothing writes that header: each item becomes the declaration C++
//! would read for it, made from the bridge's own description in the
//! semantic layer, with C++'s side of each type as cxx maps it
//! (`&str` is `::rust::Str`, `Vec<T>` is `::rust::Vec<T>`, and so on).
//! What the Rust side defines is declared: its functions, its opaque
//! types with their methods, and the records and enumerations both sides
//! share. What C++ defines is already declared by the headers the bridge
//! includes, which were read before this point.
//!
//! What Rust declares under a `cfg` condition is declared when the
//! condition holds for the platform the unit is read for
//! ([`crate::parse_bridged_for`]), as the unit's own `#if`s were decided
//! for it; each platform's unit is read on its own and the results are
//! merged later. Read for no platform ([`crate::parse_bridged`]), such an
//! item, or bridge, is an error at the marker and is not declared:
//! declaring it would put mutually exclusive declarations side by side,
//! or give a record a field it may not have.

use super::Parser;
use crate::lookup::ScopeKind;
use crate::syntax::*;
use crate::{ParseError, Token, TokenKind};
use std::rc::Rc;
use uast_semantic::bridge::{
    Bridge, BridgeFunction, BridgeItem, BridgeName, BridgeSide, BridgeTarget, BridgeType,
};

/// The namespace of the attribute a function Rust defines for a bridge is
/// declared with, whose name is the [`BridgeTarget::symbol`] it calls.
pub(crate) const BRIDGE_TARGET: &str = "uast::bridge_target";

impl Parser<'_> {
    /// The declarations of `bridges`, at the token `at`: for each item, in
    /// its namespace, what the generated header would have declared.
    pub(crate) fn bridge_declarations(
        &mut self,
        file: &str,
        bridges: &[Bridge],
        at: usize,
    ) -> Vec<Declaration> {
        let mut out = vec![];
        for bridge in bridges {
            let whole = || format!("the cxx bridge {}", bridge.name);
            if !self.configured(bridge.condition.as_deref(), whole, at) {
                continue;
            }
            for item in &bridge.items {
                // Read for no platform, a field or variant's condition
                // stands for its whole item's.
                let condition = match self.cfg {
                    Some(_) => item_condition(item),
                    None => condition_in(item),
                };
                let named = || {
                    format!(
                        "{} in the cxx bridge {}",
                        item.name().declaring,
                        bridge.name
                    )
                };
                if !self.configured(condition, named, at) {
                    continue;
                }
                // The parser's scopes learn each name in its namespace.
                let before = self.scopes.current;
                for ns in &item.name().namespace {
                    self.scopes
                        .enter_named(&Rc::from(ns.as_str()), ScopeKind::Namespace);
                }
                let made = match item {
                    BridgeItem::Record(r) => {
                        let mut members = vec![];
                        let fields: Vec<_> = r
                            .fields
                            .iter()
                            .filter(|f| self.holds(f.condition.as_deref()))
                            .collect();
                        for f in fields {
                            let ty = self.bridge_type(bridge, &f.value_type, at);
                            members.push(simple(
                                Specifiers::default(),
                                ty,
                                ident(&f.foreign, at),
                                at,
                            ));
                        }
                        members.extend(self.methods_of(bridge, &r.name.declaring, at));
                        let mut record = self.record(&r.name, members, at);
                        // `repr(align(N))`, as cxx writes it: `alignas(N)`.
                        if let Some(n) = r.alignment {
                            let arguments = self.number(i128::from(n), at);
                            record.attributes.push(Attribute {
                                namespace: None,
                                name: Rc::from("alignas"),
                                arguments: Some(arguments),
                                at,
                            });
                        }
                        Some(record)
                    }
                    BridgeItem::Enumeration(e) => {
                        let underlying = self.bridge_type(bridge, &e.repr, at);
                        let variants: Vec<_> = e
                            .variants
                            .iter()
                            .filter(|v| self.holds(v.condition.as_deref()))
                            .collect();
                        let enumerators = variants
                            .into_iter()
                            .map(|v| Enumerator {
                                name: Rc::from(v.foreign.as_str()),
                                value: Some(self.number(v.value, at)),
                                attributes: vec![],
                                at,
                            })
                            .collect();
                        self.declare_type(&e.name.foreign, ScopeKind::Enum);
                        Some(Declaration {
                            kind: DeclarationKind::Enum {
                                scoped: true,
                                name: Some(ident(&e.name.foreign, at)),
                                underlying: Some(underlying),
                                enumerators: Some(enumerators),
                            },
                            attributes: vec![],
                            at,
                        })
                    }
                    // A Rust type C++ holds only behind a reference or a
                    // `rust::Box`, with the methods Rust gives it.
                    BridgeItem::Opaque(o)
                        if o.defined_by == BridgeSide::Declaring && o.alias_of.is_none() =>
                    {
                        let members = self.methods_of(bridge, &o.name.declaring, at);
                        Some(self.record(&o.name, members, at))
                    }
                    BridgeItem::Opaque(_) => None,
                    BridgeItem::Function(f)
                        if f.defined_by == BridgeSide::Declaring
                            && f.receiver.is_none()
                            && f.of_type.is_none() =>
                    {
                        let (ty, mut declarator) =
                            self.bridge_function(bridge, f, &f.name.foreign, at);
                        // What it calls: the function Rust lowers from the
                        // bridge's file.
                        let mut path = bridge.scope.clone();
                        path.push(f.name.declaring.clone());
                        let target = BridgeTarget {
                            file: file.to_string(),
                            path,
                        };
                        declarator.attributes.push(Attribute {
                            namespace: Some(Rc::from(BRIDGE_TARGET)),
                            name: Rc::from(target.symbol()),
                            arguments: None,
                            at,
                        });
                        self.scopes
                            .declare(&Rc::from(f.name.foreign.as_str()), |m| m.value = true);
                        Some(simple_declarator(Specifiers::default(), ty, declarator, at))
                    }
                    BridgeItem::Function(_) => None,
                };
                self.scopes.current = before;
                // Each item in its own namespace, entered and left again.
                if let Some(d) = made {
                    out.push(self.in_namespaces(&item.name().namespace, d, at));
                }
            }
        }
        out
    }

    /// `d` inside the namespaces `path`, outermost first.
    fn in_namespaces(&self, path: &[String], d: Declaration, at: usize) -> Declaration {
        path.iter().rev().fold(d, |inner, ns| Declaration {
            kind: DeclarationKind::Namespace {
                name: Some(Rc::from(ns.as_str())),
                inline: false,
                body: vec![inner],
            },
            attributes: vec![],
            at,
        })
    }

    /// The record `name` with `members`, which the parser's current scope
    /// learns is a type.
    fn record(&mut self, name: &BridgeName, members: Vec<Declaration>, at: usize) -> Declaration {
        self.declare_type(&name.foreign, ScopeKind::Class);
        Declaration {
            kind: DeclarationKind::Record {
                kind: RecordKind::Struct,
                name: Some(ident(&name.foreign, at)),
                bases: vec![],
                members: Some(members),
                final_: true,
            },
            attributes: vec![],
            at,
        }
    }

    /// Records the type `name` in the parser's current scope, so that what
    /// follows reads it as a type.
    fn declare_type(&mut self, name: &str, kind: ScopeKind) {
        let id: Rc<str> = Rc::from(name);
        self.scopes.declare(&id, |m| m.ty = true);
        let before = self.scopes.current;
        self.scopes.enter_named(&id, kind);
        self.scopes.current = before;
    }

    /// Whether what is declared under `condition` is declared here: what
    /// has none always is; under one, it is when the condition holds for
    /// the platform the unit is read for, and when the unit is read for
    /// none it is not, and `what` is reported as an error at `at`.
    fn configured(
        &mut self,
        condition: Option<&str>,
        what: impl FnOnce() -> String,
        at: usize,
    ) -> bool {
        let Some(condition) = condition else {
            return true;
        };
        match self.cfg {
            Some(holds) => holds(condition),
            None => {
                self.errors.push(ParseError {
                    at,
                    message: format!(
                        "{} is declared under cfg({condition}), and the unit is read for no platform",
                        what()
                    ),
                });
                false
            }
        }
    }

    /// Whether `condition` holds for the platform the unit is read for;
    /// read for none, whether there is no condition.
    fn holds(&self, condition: Option<&str>) -> bool {
        match (condition, self.cfg) {
            (None, _) => true,
            (Some(c), Some(holds)) => holds(c),
            (Some(_), None) => false,
        }
    }

    /// The member functions the Rust side gives the type it calls
    /// `declaring`: its methods, and its associated functions as static
    /// members.
    fn methods_of(&mut self, bridge: &Bridge, declaring: &str, at: usize) -> Vec<Declaration> {
        let mut out = vec![];
        for f in bridge.functions_of(BridgeSide::Declaring) {
            let receiver = f.receiver.as_ref().map(|r| r.type_name.as_str());
            if receiver != Some(declaring) && f.of_type.as_deref() != Some(declaring) {
                continue;
            }
            // Read for no platform, one under a condition is not declared,
            // and its own item reports it.
            if !self.holds(f.condition.as_deref()) {
                continue;
            }
            let (ty, mut declarator) = self.bridge_function(bridge, f, &f.name.foreign, at);
            if let (Some(r), TypeName::Function(ft)) = (&f.receiver, &mut declarator.ty) {
                ft.qualifiers.constant = !r.mutable;
            }
            let specifiers = Specifiers {
                static_: f.receiver.is_none(),
                ..Specifiers::default()
            };
            out.push(simple_declarator(specifiers, ty, declarator, at));
        }
        out
    }

    /// A function's declaration: the result type, and its declarator.
    fn bridge_function(
        &mut self,
        bridge: &Bridge,
        f: &BridgeFunction,
        name: &str,
        at: usize,
    ) -> (TypeName, Declarator) {
        let result = match &f.returns {
            Some(t) => self.bridge_type(bridge, t, at),
            None => TypeName::Builtin(vec![Rc::from("void")]),
        };
        let parameters = f
            .parameters
            .iter()
            .map(|p| Parameter {
                name: Some(Rc::from(p.name.as_str())),
                ty: self.bridge_parameter(bridge, &p.value_type, at),
                default: None,
            })
            .collect();
        let ty = TypeName::Function(Box::new(FunctionType {
            result: result.clone(),
            parameters,
            variadic: false,
            qualifiers: Qualifiers::default(),
            reference: None,
            noexcept: !f.fallible,
        }));
        let declarator = Declarator {
            name: Some(ident(name, at)),
            ty,
            attributes: vec![],
            bit_width: None,
            initializer: None,
            definition: Definition::None,
            virt_specifiers: vec![],
            asm_label: None,
            trailing_requires: None,
            at,
        };
        (result, declarator)
    }

    /// A parameter's C++ type. cxx passes Rust's owned values and C++'s
    /// containers by value, and a Rust `Box` or `Vec` by value too.
    fn bridge_parameter(&mut self, bridge: &Bridge, t: &BridgeType, at: usize) -> TypeName {
        self.bridge_type(bridge, t, at)
    }

    /// The C++ type cxx gives `t`.
    pub(crate) fn bridge_type(&mut self, bridge: &Bridge, t: &BridgeType, at: usize) -> TypeName {
        let builtin =
            |words: &[&str]| TypeName::Builtin(words.iter().map(|w| Rc::from(*w)).collect());
        match t {
            BridgeType::Boolean => builtin(&["bool"]),
            BridgeType::Integer { bits, signed } => match (bits, signed) {
                (8, true) => builtin(&["signed", "char"]),
                (8, false) => builtin(&["unsigned", "char"]),
                (16, true) => builtin(&["short"]),
                (16, false) => builtin(&["unsigned", "short"]),
                (32, true) => builtin(&["int"]),
                (32, false) => builtin(&["unsigned", "int"]),
                // `std::int64_t` is `long` where the host tools run (LP64).
                (_, true) => builtin(&["long"]),
                (_, false) => builtin(&["unsigned", "long"]),
            },
            BridgeType::Size { signed: true } => builtin(&["long"]),
            BridgeType::Size { signed: false } => builtin(&["unsigned", "long"]),
            BridgeType::Float { bits: 32 } => builtin(&["float"]),
            BridgeType::Float { .. } => builtin(&["double"]),
            BridgeType::CChar => builtin(&["char"]),
            BridgeType::Text { owned: false } => global(&["rust", "Str"], vec![], at),
            BridgeType::Text { owned: true } => global(&["rust", "String"], vec![], at),
            BridgeType::ForeignText => global(&["std", "string"], vec![], at),
            BridgeType::Named(name) => self.named(bridge, name, at),
            BridgeType::Reference { to, mutable, .. } => {
                let inner = self.bridge_type(bridge, to, at);
                TypeName::LvalueReference(Box::new(constant(inner, !mutable)))
            }
            BridgeType::Pointer { to, mutable } => {
                let inner = self.bridge_type(bridge, to, at);
                TypeName::Pointer(Box::new(constant(inner, !mutable)))
            }
            BridgeType::Slice { of, mutable } => {
                let inner = self.bridge_type(bridge, of, at);
                global(&["rust", "Slice"], vec![constant(inner, !mutable)], at)
            }
            BridgeType::Owned(of) => self.wrapped(bridge, &["rust", "Box"], of, at),
            BridgeType::ForeignOwned(of) => self.wrapped(bridge, &["std", "unique_ptr"], of, at),
            BridgeType::Shared(of) => self.wrapped(bridge, &["std", "shared_ptr"], of, at),
            BridgeType::Weak(of) => self.wrapped(bridge, &["std", "weak_ptr"], of, at),
            BridgeType::List(of) => self.wrapped(bridge, &["rust", "Vec"], of, at),
            BridgeType::ForeignList(of) => self.wrapped(bridge, &["std", "vector"], of, at),
            BridgeType::Array { of, length } => {
                let inner = self.bridge_type(bridge, of, at);
                let length = self.number(i128::from(*length), at);
                let mut ty = global(&["std", "array"], vec![inner], at);
                if let TypeName::Named(n) = &mut ty
                    && let Some(Some(args)) = n.parts.last_mut().map(|p| p.arguments.as_mut())
                {
                    args.push(TemplateArgument::Expression(length));
                }
                ty
            }
            // `rust::Fn<R(Args...)>`.
            BridgeType::Function {
                parameters,
                returns,
                ..
            } => {
                let result = match returns {
                    Some(r) => self.bridge_type(bridge, r, at),
                    None => builtin(&["void"]),
                };
                let parameters = parameters
                    .iter()
                    .map(|p| Parameter {
                        name: None,
                        ty: self.bridge_type(bridge, p, at),
                        default: None,
                    })
                    .collect();
                let f = TypeName::Function(Box::new(FunctionType {
                    result,
                    parameters,
                    variadic: false,
                    qualifiers: Qualifiers::default(),
                    reference: None,
                    noexcept: false,
                }));
                global(&["rust", "Fn"], vec![f], at)
            }
        }
    }

    fn wrapped(
        &mut self,
        bridge: &Bridge,
        template: &[&str],
        of: &BridgeType,
        at: usize,
    ) -> TypeName {
        let inner = self.bridge_type(bridge, of, at);
        global(template, vec![inner], at)
    }

    /// The type a bridge's item named `declaring` on the Rust side is in
    /// C++: its foreign name in its namespace, from the root.
    fn named(&mut self, bridge: &Bridge, declaring: &str, at: usize) -> TypeName {
        // The one declared here: of two under exclusive conditions, the
        // one whose condition holds (the bridge's own is in each item's).
        let item = bridge.items.iter().find(|i| {
            !matches!(i, BridgeItem::Function(_))
                && i.name().declaring == declaring
                && self.holds(item_condition(i))
        });
        let (namespace, foreign) = match item {
            Some(i) => (i.name().namespace.clone(), i.name().foreign.clone()),
            None => (bridge.namespace.clone(), declaring.to_string()),
        };
        let mut path: Vec<&str> = namespace.iter().map(String::as_str).collect();
        path.push(&foreign);
        global(&path, vec![], at)
    }

    /// A number written nowhere: its tokens, made after the unit's.
    fn number(&mut self, value: i128, at: usize) -> Tokens {
        let start = self.tokens.len() + self.synthetic.len();
        let like = self.tokens.get(at).cloned();
        let token = |kind, text: &str| Token {
            kind,
            text: Rc::from(text),
            file: like.as_ref().map_or(crate::FileId(0), |t| t.file),
            at: like.as_ref().map_or(0, |t| t.at),
        };
        let magnitude = value.unsigned_abs();
        if value < 0 && magnitude > i64::MAX as u128 {
            // No signed literal holds it (`i64::MIN`): one less, less one,
            // as `<climits>` writes `LLONG_MIN`.
            for (kind, text) in [
                (TokenKind::Punctuator, "(".to_string()),
                (TokenKind::Punctuator, "-".to_string()),
                (TokenKind::Number, (magnitude - 1).to_string()),
                (TokenKind::Punctuator, "-".to_string()),
                (TokenKind::Number, "1".to_string()),
                (TokenKind::Punctuator, ")".to_string()),
            ] {
                self.synthetic.push(token(kind, &text));
            }
        } else {
            if value < 0 {
                self.synthetic.push(token(TokenKind::Punctuator, "-"));
            }
            self.synthetic
                .push(token(TokenKind::Number, &magnitude.to_string()));
        }
        start..self.tokens.len() + self.synthetic.len()
    }
}

/// The `cfg` condition `item` itself is declared under, when it has one.
fn item_condition(item: &BridgeItem) -> Option<&str> {
    match item {
        BridgeItem::Record(r) => r.condition.as_deref(),
        BridgeItem::Enumeration(e) => e.condition.as_deref(),
        BridgeItem::Opaque(o) => o.condition.as_deref(),
        BridgeItem::Function(f) => f.condition.as_deref(),
    }
}

/// The `cfg` condition `item` or any of its parts is declared under, when
/// there is one: a field or variant under one changes its record's layout
/// or its enumeration's values, so the whole item has it.
fn condition_in(item: &BridgeItem) -> Option<&str> {
    let condition = match item {
        BridgeItem::Record(r) => r
            .condition
            .as_ref()
            .or_else(|| r.fields.iter().find_map(|f| f.condition.as_ref())),
        BridgeItem::Enumeration(e) => e
            .condition
            .as_ref()
            .or_else(|| e.variants.iter().find_map(|v| v.condition.as_ref())),
        BridgeItem::Opaque(o) => o.condition.as_ref(),
        BridgeItem::Function(f) => f.condition.as_ref(),
    };
    condition.map(String::as_str)
}

fn ident(name: &str, at: usize) -> Name {
    Name {
        global: false,
        parts: vec![NamePart {
            name: UnqualifiedName::Identifier(Rc::from(name)),
            arguments: None,
            template_keyword: false,
            at,
        }],
    }
}

/// `::a::b<args>`.
fn global(path: &[&str], arguments: Vec<TypeName>, at: usize) -> TypeName {
    let mut parts: Vec<NamePart> = path
        .iter()
        .map(|p| NamePart {
            name: UnqualifiedName::Identifier(Rc::from(*p)),
            arguments: None,
            template_keyword: false,
            at,
        })
        .collect();
    if !arguments.is_empty()
        && let Some(last) = parts.last_mut()
    {
        last.arguments = Some(arguments.into_iter().map(TemplateArgument::Type).collect());
    }
    TypeName::Named(Name {
        global: true,
        parts,
    })
}

fn constant(t: TypeName, yes: bool) -> TypeName {
    if !yes {
        return t;
    }
    TypeName::Qualified(
        Qualifiers {
            constant: true,
            volatile: false,
        },
        Box::new(t),
    )
}

fn simple(specifiers: Specifiers, ty: TypeName, name: Name, at: usize) -> Declaration {
    let declarator = Declarator {
        name: Some(name),
        ty: ty.clone(),
        attributes: vec![],
        bit_width: None,
        initializer: None,
        definition: Definition::None,
        virt_specifiers: vec![],
        asm_label: None,
        trailing_requires: None,
        at,
    };
    simple_declarator(specifiers, ty, declarator, at)
}

fn simple_declarator(
    specifiers: Specifiers,
    ty: TypeName,
    declarator: Declarator,
    at: usize,
) -> Declaration {
    Declaration {
        kind: DeclarationKind::Simple {
            specifiers,
            ty,
            declarators: vec![declarator],
        },
        attributes: vec![],
        at,
    }
}
