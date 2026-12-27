//! Types and names spelled as clang spells them.

use super::{Arg, Context, EntityId, EntityKind, Sema, Type, TypeId, Value};
use crate::syntax::{Name, NamePart, UnqualifiedName};

impl Sema {
    /// How clang spells a type: as written for sugar, fully qualified for
    /// a canonical type.
    pub fn spelling(&mut self, t: TypeId) -> String {
        self.print_with(t, String::new())
    }

    /// Spells `t` around a declarator's text (`*`, `[3]`, `(*)`), inside
    /// out, as C++ declarations are written.
    fn print_with(&mut self, t: TypeId, inner: String) -> String {
        let join = |base: String, inner: &str| {
            if inner.is_empty() {
                base
            } else if inner.starts_with('[') || inner.starts_with('(') && !inner.starts_with("(*") {
                format!("{base}{inner}")
            } else {
                format!("{base} {inner}")
            }
        };
        match self.ty(t).clone() {
            Type::Qualified {
                inner: q,
                constant,
                volatile,
            } => {
                let mut words = vec![];
                if constant {
                    words.push("const");
                }
                if volatile {
                    words.push("volatile");
                }
                let words = words.join(" ");
                let pointer_like = matches!(
                    self.ty(q),
                    Type::Pointer(_)
                        | Type::LValueReference(_)
                        | Type::RValueReference(_)
                        | Type::MemberPointer { .. }
                );
                if pointer_like {
                    let inner = if inner.is_empty() {
                        words
                    } else {
                        format!("{words} {inner}")
                    };
                    self.print_with(q, inner)
                } else {
                    let base = self.print_with(q, String::new());
                    join(format!("{words} {base}"), &inner)
                }
            }
            Type::Pointer(p) => self.indirect(p, "*", inner),
            Type::LValueReference(p) => self.indirect(p, "&", inner),
            Type::RValueReference(p) => self.indirect(p, "&&", inner),
            Type::MemberPointer { class, pointee } => {
                let c = self.spelling(class);
                self.indirect(pointee, &format!("{c}::*"), inner)
            }
            Type::ConstantArray { element, size } => {
                self.print_with(element, format!("{inner}[{size}]"))
            }
            Type::IncompleteArray(element) => self.print_with(element, format!("{inner}[]")),
            Type::DependentArray { element, size } => {
                let s = self.token_text(size);
                self.print_with(element, format!("{inner}[{s}]"))
            }
            Type::Function {
                result,
                parameters,
                variadic,
            } => {
                let mut ps: Vec<String> = parameters.iter().map(|p| self.spelling(*p)).collect();
                if variadic {
                    ps.push("...".into());
                }
                let suffix = format!("({})", ps.join(", "));
                let declarator = if inner.is_empty() {
                    suffix
                } else {
                    format!("({inner}){suffix}")
                };
                let r = self.spelling(result);
                format!("{r} {declarator}")
            }
            _ => {
                let base = self.base_spelling(t);
                join(base, &inner)
            }
        }
    }

    fn indirect(&mut self, pointee: TypeId, mark: &str, inner: String) -> String {
        let inner = format!("{mark}{inner}");
        let wraps = matches!(
            self.ty(pointee),
            Type::ConstantArray { .. } | Type::IncompleteArray(_) | Type::Function { .. }
        );
        if wraps {
            self.print_with(pointee, format!("({inner})"))
        } else {
            self.print_with(pointee, inner)
        }
    }

    /// A type that has no declarator part: a name, a builtin.
    fn base_spelling(&mut self, t: TypeId) -> String {
        match self.ty(t).clone() {
            Type::Builtin(b) => b.spelling().to_string(),
            Type::Record(e) | Type::Enum(e) => self.entity_spelling(e),
            Type::Typedef { declaration, .. } => self.entity(declaration).name.to_string(),
            Type::Elaborated { qualifier, named } => {
                let bare = self.bare_spelling(named);
                format!("{qualifier}{bare}")
            }
            Type::Specialization {
                template,
                arguments,
                ..
            } => {
                let name = if self.qualify_templates || self.linkage_spellings {
                    self.entity_spelling(template)
                } else {
                    self.entity(template).name.to_string()
                };
                let args = self.arguments_spelling(&arguments);
                format!("{name}<{args}>")
            }
            Type::Parameter(p) => self.parameter_spelling(p),
            Type::Substituted { replacement, .. } => self.spelling(replacement),
            Type::DependentName {
                qualifier,
                name,
                arguments,
            } => {
                let q = self.spelling(qualifier);
                match arguments {
                    Some(a) => {
                        let a = self.arguments_spelling(&a);
                        format!("{q}::{name}<{a}>")
                    }
                    None => format!("{q}::{name}"),
                }
            }
            Type::Unknown(s) | Type::Decltype(s) => s.to_string(),
            Type::Atomic(inner) => {
                let i = self.spelling(inner);
                format!("_Atomic({i})")
            }
            Type::InitList(items) => {
                let items: Vec<String> = items.iter().map(|(i, _)| self.spelling(*i)).collect();
                format!("{{{}}}", items.join(", "))
            }
            Type::Vector { element, bytes } => {
                let e = self.spelling(element);
                let each = self.size_align(element).map_or(1, |s| s.0.max(1));
                let n = bytes / each;
                format!("__attribute__((__vector_size__({n} * sizeof({e})))) {e}")
            }
            _ => self.spelling(t),
        }
    }

    /// A name type without its qualifier, as written after one.
    fn bare_spelling(&mut self, t: TypeId) -> String {
        match self.ty(t).clone() {
            Type::Record(e) => {
                let name = self.entity(e).name.to_string();
                match self.record(e).and_then(|r| r.arguments.clone()) {
                    Some(args) => {
                        let a = self.arguments_spelling(&args);
                        format!("{name}<{a}>")
                    }
                    None => name,
                }
            }
            Type::Enum(e) => self.entity(e).name.to_string(),
            _ => self.base_spelling(t),
        }
    }

    fn parameter_spelling(&self, p: EntityId) -> String {
        let name = &self.entity(p).name;
        if name.is_empty() || self.parameters_by_place {
            match &self.entity(p).kind {
                EntityKind::TemplateParameter(tp) => format!("type-parameter-0-{}", tp.index),
                _ => String::new(),
            }
        } else {
            name.to_string()
        }
    }

    /// The fully qualified name of a declaration, as a canonical type
    /// prints it: inline namespaces left out, specializations with their
    /// arguments.
    pub fn qualified_spelling(&mut self, e: EntityId) -> String {
        self.qualified_spelling_with(e, false)
    }

    /// The fully qualified name of a declaration with every enclosing
    /// namespace named, inline ones included: what declarations in
    /// different units link by.
    pub fn linkage_spelling(&mut self, e: EntityId) -> String {
        self.qualified_spelling_with(e, true)
    }

    /// The fully qualified name of a declaration as a type in a signature
    /// spells it: like [`linkage_spelling`](Self::linkage_spelling) while
    /// [`Sema::linkage_spellings`] is set, else like
    /// [`qualified_spelling`](Self::qualified_spelling).
    fn entity_spelling(&mut self, e: EntityId) -> String {
        self.qualified_spelling_with(e, self.linkage_spellings)
    }

    fn qualified_spelling_with(&mut self, e: EntityId, inline_namespaces: bool) -> String {
        let mut parts = vec![];
        let mut current = Some(e);
        while let Some(c) = current {
            if c == EntityId::UNIT {
                break;
            }
            let entity = self.entity(c);
            let parent = entity.parent;
            match &entity.kind {
                EntityKind::Namespace { inline, .. } => {
                    if entity.name.is_empty() {
                        parts.push("(anonymous namespace)".to_string());
                    } else if inline_namespaces || !*inline {
                        parts.push(entity.name.to_string());
                    }
                }
                EntityKind::Linkage(_) => {}
                EntityKind::Record(r) => {
                    let name = if entity.name.is_empty() {
                        self.unnamed
                            .get(&c)
                            .map_or_else(|| "(anonymous)".to_string(), |n| n.to_string())
                    } else {
                        entity.name.to_string()
                    };
                    match r.arguments.clone() {
                        Some(args) => {
                            let a = self.arguments_spelling(&args);
                            parts.push(format!("{name}<{a}>"));
                        }
                        None => parts.push(name),
                    }
                }
                EntityKind::Enumeration(en) => {
                    // An unscoped enumeration's enumerators are named
                    // without it; the enumeration itself is named.
                    let _ = en;
                    match self.unnamed.get(&c) {
                        Some(n) if entity.name.is_empty() => parts.push(n.to_string()),
                        _ => parts.push(entity.name.to_string()),
                    }
                }
                EntityKind::Block => parts.push(format!("(block {})", c.0)),
                _ => parts.push(entity.name.to_string()),
            }
            current = parent;
        }
        parts.reverse();
        parts.join("::")
    }

    /// The fully qualified name of a friend function as a member of the
    /// namespace around its class: `N::operator+`, not
    /// `N::A::operator+`, where the linker finds it.
    pub fn friend_spelling(&mut self, e: EntityId) -> String {
        let Some(namespace) = self.enclosing_namespace(e) else {
            return self.linkage_spelling(e);
        };
        let name = self.entity(e).name.to_string();
        let namespace = self.linkage_spelling(namespace);
        if namespace.is_empty() {
            name
        } else {
            format!("{namespace}::{name}")
        }
    }

    pub fn arguments_spelling(&mut self, args: &[Arg]) -> String {
        let parts: Vec<String> = args
            .iter()
            .filter(|a| !matches!(a, Arg::Pack(items) if items.is_empty()))
            .map(|a| self.argument_spelling(a))
            .collect();
        parts.join(", ")
    }

    pub fn argument_spelling(&mut self, a: &Arg) -> String {
        match a {
            Arg::Type(t) => self.spelling(*t),
            Arg::Written(_, text) => text.to_string(),
            Arg::Value(v) => self.value_spelling(*v),
            Arg::Template(e) => {
                if matches!(self.entity(*e).kind, EntityKind::TemplateParameter(_)) {
                    self.entity(*e).name.to_string()
                } else {
                    self.entity_spelling(*e)
                }
            }
            Arg::Pack(items) => self.arguments_spelling(items),
            Arg::Dependent(tokens, _) => self.token_text(tokens.clone()),
        }
    }

    /// A canonical template argument's value, as clang prints it.
    pub fn value_spelling(&mut self, v: Value) -> String {
        match v {
            Value::Integer(i, ty) => {
                let c = self.canonical(ty);
                match self.ty(c).clone() {
                    Type::Builtin(super::Builtin::Bool) => {
                        if i != 0 { "true" } else { "false" }.to_string()
                    }
                    Type::Enum(e) => {
                        let def = self.definition(e).unwrap_or(e);
                        let constants = self.entity(def).children.clone();
                        for k in constants {
                            if let Ok(Value::Integer(x, _)) = self.enumerator_value(k)
                                && x == i
                            {
                                return self.qualified_spelling(k);
                            }
                        }
                        let name = self.qualified_spelling(e);
                        format!("({name}){i}")
                    }
                    _ => i.to_string(),
                }
            }
            Value::Address(e) => format!("&{}", self.qualified_spelling(e)),
            Value::Null => "nullptr".to_string(),
            Value::Object(o) => {
                let object = self.object(o).clone();
                let ty = self.spelling(object.ty);
                let mut members = vec![];
                for (_, v) in object.fields.iter() {
                    members.push(match v {
                        Value::Integer(i, _) => i.to_string(),
                        v => self.value_spelling(*v),
                    });
                }
                format!("{ty}{{{}}}", members.join(", "))
            }
        }
    }

    /// A name as written, its template arguments spelled as read.
    pub fn name_text(&mut self, name: &Name, ctx: &Context) -> String {
        let mut out = String::new();
        if name.global {
            out.push_str("::");
        }
        for (i, p) in name.parts.iter().enumerate() {
            if i > 0 {
                out.push_str("::");
            }
            let text = self.part_text(p, ctx);
            out.push_str(&text);
        }
        out
    }

    pub fn part_text(&mut self, part: &NamePart, ctx: &Context) -> String {
        let mut out = match &part.name {
            UnqualifiedName::Identifier(i) => i.to_string(),
            UnqualifiedName::Operator(o) => o.function_name().to_string(),
            UnqualifiedName::Literal(l) => format!("operator\"\"{l}"),
            UnqualifiedName::Destructor(d) => format!("~{d}"),
            UnqualifiedName::Conversion(_) => "operator".to_string(),
            UnqualifiedName::Decltype(t) => format!("decltype({})", self.token_text(t.clone())),
        };
        if let Some(args) = &part.arguments {
            let args = self.resolve_arguments(args, ctx);
            let a = self.arguments_spelling(&args);
            out.push('<');
            out.push_str(&a);
            out.push('>');
        }
        out
    }
}
