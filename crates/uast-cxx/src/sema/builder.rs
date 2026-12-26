use std::rc::Rc;

use super::{
    Alias, Entity, EntityId, EntityKind, Enumeration, Field, Function, FunctionKind, ParameterKind,
    Record, RecordParts, Sema, TemplateParameter as Parameter, Variable,
};
use crate::syntax::{
    Attribute, Declaration, DeclarationKind, Definition, Name, RecordKind, TemplateParameter,
    TypeName, UnqualifiedName,
};

/// Makes a unit's entities from its declarations, in order, keeping the
/// `#pragma pack` state they were read under.
#[derive(Debug, Default)]
pub struct Builder {
    /// Inside a declaration's type: a class defined there is not a member.
    typed: usize,
    pack: Option<u64>,
    pack_stack: Vec<Option<u64>>,
    /// The template headers before the last of a declaration being
    /// built (`template <class T> template <class U> ...`), outermost
    /// first.
    outer_headers: Vec<Vec<EntityId>>,
}

impl Builder {
    /// Declares what a declaration declares as members of `parent`, whose
    /// names go in the scope `scope`. `parameters` are the template
    /// parameters it is declared with. Returns the main entity it made.
    pub fn declare(
        &mut self,
        sema: &mut Sema,
        declaration: Declaration,
        parent: EntityId,
        scope: EntityId,
        parameters: Option<Vec<EntityId>>,
    ) -> Option<EntityId> {
        let Declaration {
            kind,
            attributes,
            at,
        } = declaration;
        let attributes: Rc<[Attribute]> = Rc::from(attributes);
        match kind {
            DeclarationKind::Namespace { name, inline, body } => {
                let name: Rc<str> = name.unwrap_or_else(|| Rc::from(""));
                let existing = sema.scopes[&scope].names.get(&name).and_then(|ids| {
                    ids.iter()
                        .copied()
                        .find(|i| matches!(sema.entity(*i).kind, EntityKind::Namespace { .. }))
                });
                // An inline namespace keeps its inline-ness when reopened
                // without `inline`: its members stay in the enclosing
                // namespace, and their names link without its name.
                let inherited_inline = existing.is_some_and(|e| {
                    matches!(
                        sema.entity(e).kind,
                        EntityKind::Namespace { inline: true, .. }
                    )
                });
                let id = new(
                    sema,
                    EntityKind::Unit,
                    name.clone(),
                    parent,
                    Some(at),
                    attributes,
                );
                let first = existing.unwrap_or(id);
                let inline = inline || inherited_inline;
                sema.entity_mut(id).kind = EntityKind::Namespace { inline, first };
                if existing.is_none() {
                    sema.scopes.insert(id, Default::default());
                    let table = sema.scopes.get_mut(&scope).expect("a scope");
                    if name.is_empty() {
                        table.names.entry(name).or_default().push(id);
                        table.using.push((id, None));
                    } else {
                        table.add(&name, id);
                    }
                    if inline {
                        table.inline.push(id);
                    }
                }
                for d in body {
                    self.declare(sema, d, id, first, None);
                }
                Some(id)
            }
            DeclarationKind::Linkage { body, language } => {
                let id = new(
                    sema,
                    EntityKind::Linkage(language),
                    Rc::from(""),
                    parent,
                    Some(at),
                    attributes,
                );
                for d in body {
                    self.declare(sema, d, id, scope, None);
                }
                Some(id)
            }
            DeclarationKind::Template {
                parameters: written,
                requires,
                declaration,
            } => {
                let params = self.parameters(sema, written, parent);
                // `template <class T> template <class U>`: the headers
                // before the last, in order.
                if let Some(given) = parameters {
                    self.outer_headers.push(given);
                }
                let main = self.declare(sema, *declaration, parent, scope, Some(params.clone()));
                self.outer_headers.clear();
                if let (Some(main), Some(requires)) = (main, requires) {
                    sema.constraints.insert(main, requires);
                }
                if let Some(main) = main {
                    for p in params {
                        sema.entity_mut(p).parent = Some(main);
                    }
                }
                main
            }
            DeclarationKind::Instantiation { .. } => None,
            DeclarationKind::Record {
                kind,
                name,
                bases,
                members,
                final_,
            } => {
                let anonymous = name.is_none() && members.is_some() && self.typed == 0;
                let made = self.record(
                    sema,
                    RecordParts {
                        kind,
                        name,
                        bases,
                        members,
                        final_,
                        at,
                        attributes,
                    },
                    parent,
                    scope,
                    parameters,
                );
                // An anonymous struct or union is held as an unnamed
                // member.
                if anonymous && matches!(sema.entity(parent).kind, EntityKind::Record(_)) {
                    let ty = TypeName::Defined(Box::new(Declaration {
                        kind: DeclarationKind::Empty,
                        attributes: vec![],
                        at,
                    }));
                    new(
                        sema,
                        EntityKind::Field(Box::new(Field {
                            ty: Rc::new(ty),
                            bit_width: None,
                            mutable: false,
                            default: None,
                        })),
                        Rc::from(""),
                        parent,
                        Some(at),
                        Rc::from([]),
                    );
                }
                made
            }
            DeclarationKind::Enum {
                scoped,
                name,
                underlying,
                enumerators,
            } => {
                let (name, name_at) = match &name {
                    Some(n) => (identifier(n), n.last().at),
                    None => (Rc::from(""), at),
                };
                let defined = enumerators.is_some();
                let id = new(
                    sema,
                    EntityKind::Enumeration(Box::new(Enumeration {
                        scoped,
                        underlying: underlying.map(Rc::new),
                        defined,
                    })),
                    name.clone(),
                    parent,
                    Some(name_at),
                    attributes,
                );
                sema.defined_at.insert(at, id);
                let first = sema.first_enum(id);
                sema.scopes.get_mut(&scope).expect("a scope").add(&name, id);
                if defined {
                    sema.definitions.insert(first, id);
                    sema.scopes.insert(id, Default::default());
                }
                let mut previous = None;
                for e in enumerators.unwrap_or_default() {
                    let c = new(
                        sema,
                        EntityKind::Enumerator {
                            value: e.value,
                            previous,
                        },
                        e.name.clone(),
                        id,
                        Some(e.at),
                        Rc::from(e.attributes),
                    );
                    previous = Some(c);
                    sema.scopes
                        .get_mut(&id)
                        .expect("an enum scope")
                        .add(&e.name, c);
                    if !scoped {
                        sema.scopes
                            .get_mut(&scope)
                            .expect("a scope")
                            .add(&e.name, c);
                    }
                }
                Some(id)
            }
            DeclarationKind::Alias { name, ty } => {
                let id = new(
                    sema,
                    EntityKind::Alias(Box::new(Alias {
                        ty: Rc::new(ty),
                        using: true,
                        parameters,
                    })),
                    name.clone(),
                    parent,
                    Some(at + 1),
                    attributes,
                );
                self.declare_defined_in(sema, id, scope);
                sema.scopes.get_mut(&scope).expect("a scope").add(&name, id);
                Some(id)
            }
            DeclarationKind::Using(declarators) => {
                let mut first = None;
                for d in declarators {
                    let name = match &d.name.last().name {
                        UnqualifiedName::Identifier(i) => i.clone(),
                        _ => Rc::from(""),
                    };
                    let name_at = d.name.last().at;
                    let id = new(
                        sema,
                        EntityKind::Using(Rc::new(d)),
                        name.clone(),
                        parent,
                        Some(name_at),
                        attributes.clone(),
                    );
                    // `using Base::Base;` inherits constructors and names
                    // nothing.
                    if !inherits_constructors(sema, id) {
                        sema.scopes.get_mut(&scope).expect("a scope").add(&name, id);
                    }
                    first.get_or_insert(id);
                }
                first
            }
            DeclarationKind::UsingDirective { name } => {
                let id = new(
                    sema,
                    EntityKind::UsingDirective(Rc::new(name.clone())),
                    Rc::from(""),
                    parent,
                    Some(at),
                    attributes,
                );
                if let Some(ns) = sema.find_namespace(&name, parent) {
                    let table = sema.scopes.get_mut(&scope).expect("a scope");
                    if !table.using.iter().any(|(u, _)| *u == ns) {
                        table.using.push((ns, Some(at)));
                    }
                }
                Some(id)
            }
            DeclarationKind::UsingEnum { name } => {
                let id = new(
                    sema,
                    EntityKind::UsingEnum(Rc::new(name.clone())),
                    Rc::from(""),
                    parent,
                    Some(at),
                    attributes,
                );
                if let Some(e) = sema.find_type_entity(&name, parent)
                    && let Some(def) = sema.definition(e)
                {
                    let constants = sema.entity(def).children.clone();
                    for c in constants {
                        let n = sema.entity(c).name.clone();
                        sema.scopes.get_mut(&scope).expect("a scope").add(&n, c);
                    }
                }
                Some(id)
            }
            DeclarationKind::NamespaceAlias { name, target } => {
                let id = new(
                    sema,
                    EntityKind::NamespaceAlias(Rc::new(target)),
                    name.clone(),
                    parent,
                    Some(at + 1),
                    attributes,
                );
                sema.scopes.get_mut(&scope).expect("a scope").add(&name, id);
                Some(id)
            }
            DeclarationKind::Simple {
                specifiers,
                ty,
                declarators,
            } => {
                if let TypeName::Defined(d) = strip_qualifiers(&ty) {
                    let inner = (**d).clone();
                    self.typed += 1;
                    self.declare(sema, inner, parent, scope, None);
                    self.typed -= 1;
                }
                // `class X;` declares the class, and a template's
                // declaration may give its parameters' defaults.
                if declarators.is_empty()
                    && !specifiers.friend
                    && let TypeName::Elaborated(key, name) = &ty
                {
                    let kind = match &**key {
                        "class" => Some(RecordKind::Class),
                        "struct" => Some(RecordKind::Struct),
                        "union" => Some(RecordKind::Union),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        return self.record(
                            sema,
                            RecordParts {
                                kind,
                                name: Some(name.clone()),
                                bases: vec![],
                                members: None,
                                final_: false,
                                at,
                                attributes,
                            },
                            parent,
                            scope,
                            parameters,
                        );
                    }
                }
                let in_record = matches!(sema.entity(parent).kind, EntityKind::Record(_));
                let mut first = None;
                for d in declarators {
                    let Some(name) = &d.name else {
                        // An unnamed bit-field.
                        if in_record && d.bit_width.is_some() {
                            let id = new(
                                sema,
                                EntityKind::Field(Box::new(Field {
                                    ty: Rc::new(d.ty.clone()),
                                    bit_width: d.bit_width.clone(),
                                    mutable: false,
                                    default: None,
                                })),
                                Rc::from(""),
                                parent,
                                Some(d.at),
                                attributes.clone(),
                            );
                            first.get_or_insert(id);
                        }
                        continue;
                    };
                    // `template <...> constexpr bool ranges::v<A<T>> = ...;`:
                    // a variable template's specialization declared outside
                    // the template's namespace, declared in it.
                    let elsewhere = (name.is_qualified()
                        && !specifiers.friend
                        && !specifiers.typedef
                        && name.last().arguments.is_some()
                        && !matches!(d.ty, TypeName::Function(_)))
                    .then(|| variable_template_scope(sema, name, parent))
                    .flatten();
                    // It is a member of the template's scope, where its
                    // initializer is read; its arguments are read where
                    // it is written, `written_in`.
                    let written_in = parent;
                    let (parent, scope) = elsewhere.unwrap_or((parent, scope));
                    if name.is_qualified() && !specifiers.friend && elsewhere.is_none() {
                        // A member defined out of its class, or a
                        // redeclaration: the entity is its first
                        // declaration's, which a definition gives its body
                        // once all are declared.
                        // `= default` outside the class defines it too.
                        if let TypeName::Function(_) = &d.ty
                            && matches!(d.definition, Definition::Body(_) | Definition::Default)
                        {
                            self.out_of_class(sema, name, &d, parent, parameters.clone());
                        } else if !matches!(d.ty, TypeName::Function(_))
                            && !specifiers.typedef
                            && parameters.is_none()
                            && self.outer_headers.is_empty()
                        {
                            out_of_class_variable(sema, name, &d, parent, specifiers.extern_);
                        }
                        continue;
                    }
                    let mut attrs: Vec<Attribute> = attributes.to_vec();
                    attrs.extend(d.attributes.iter().cloned());
                    let attrs: Rc<[Attribute]> = Rc::from(attrs);
                    let spelled = spelling(name);
                    let name_at = name.last().at;
                    // A friend function declared or defined in its class is
                    // a function of the namespace around it that only
                    // argument-dependent lookup finds; it is kept with the
                    // class, in whose scope its declaration is read.
                    let friend_function = specifiers.friend
                        && in_record
                        && !name.is_qualified()
                        && matches!(d.ty, TypeName::Function(_));
                    let hidden_friend =
                        friend_function && matches!(d.definition, Definition::Body(_));
                    let friend_declaration = friend_function && !hidden_friend;
                    if specifiers.friend && !friend_function {
                        new(
                            sema,
                            EntityKind::Friend,
                            Rc::from(""),
                            parent,
                            Some(at),
                            attrs,
                        );
                        continue;
                    }
                    let kind = if specifiers.typedef {
                        EntityKind::Alias(Box::new(Alias {
                            ty: Rc::new(d.ty.clone()),
                            using: false,
                            parameters: parameters.clone(),
                        }))
                    } else if let TypeName::Function(_) = &d.ty {
                        let kind = match &name.last().name {
                            UnqualifiedName::Destructor(_) => FunctionKind::Destructor,
                            UnqualifiedName::Conversion(_) => FunctionKind::Conversion,
                            UnqualifiedName::Identifier(i)
                                if in_record && **i == *sema.entity(parent).name =>
                            {
                                FunctionKind::Constructor
                            }
                            _ if in_record && !friend_function => FunctionKind::Method,
                            _ => FunctionKind::Free,
                        };
                        // A conversion function returns the type it names.
                        let ty = match (&name.last().name, &d.ty) {
                            (UnqualifiedName::Conversion(target), TypeName::Function(ft)) => {
                                let mut ft = ft.clone();
                                ft.result = (**target).clone();
                                TypeName::Function(ft)
                            }
                            _ => d.ty.clone(),
                        };
                        EntityKind::Function(Box::new(Function {
                            kind,
                            ty: Rc::new(ty),
                            definition: d.definition.clone(),
                            is_static: specifiers.static_,
                            is_virtual: specifiers.virtual_
                                || !d.virt_specifiers.is_empty()
                                || matches!(d.definition, Definition::Pure),
                            constexpr: specifiers.constexpr || specifiers.consteval,
                            parameters: parameters.clone(),
                            asm_label: d.asm_label.as_deref().map(Rc::from),
                            trailing_requires: d.trailing_requires.clone(),
                        }))
                    } else if in_record && !specifiers.static_ {
                        EntityKind::Field(Box::new(Field {
                            ty: Rc::new(d.ty.clone()),
                            bit_width: d.bit_width.clone(),
                            mutable: specifiers.mutable,
                            default: d.initializer.clone(),
                        }))
                    } else {
                        EntityKind::Variable(Box::new(Variable {
                            ty: Rc::new(d.ty.clone()),
                            initializer: d.initializer.clone(),
                            constexpr: specifiers.constexpr,
                            is_static: specifiers.static_,
                            is_extern: specifiers.extern_,
                            is_inline: specifiers.inline,
                            defined_outside: None,
                            parameters: parameters.clone(),
                            written_arguments: name.last().arguments.clone().map(Rc::from),
                        }))
                    };
                    let id = new(sema, kind, spelled.clone(), parent, Some(name_at), attrs);
                    if elsewhere.is_some() {
                        // Not a member of any scope: only a place to read
                        // from.
                        let header = sema.push(Entity {
                            kind: sema.entity(id).kind.clone(),
                            name: spelled.clone(),
                            parent: Some(written_in),
                            at: Some(name_at),
                            attributes: Rc::from(Vec::<Attribute>::new()),
                            children: vec![],
                            pattern: None,
                        });
                        sema.header_scopes.insert(id, header);
                    }
                    if let Some(params) = &parameters {
                        for p in params {
                            sema.entity_mut(*p).parent = Some(id);
                        }
                    }
                    if hidden_friend || friend_declaration {
                        sema.hidden_friends.insert(id);
                        if friend_declaration && let Some(r) = sema.record_mut(parent) {
                            r.friend_declarations.push(id);
                        }
                        first.get_or_insert(id);
                        continue;
                    }
                    // A variable template's specialization is found through
                    // its template.
                    if let EntityKind::Variable(v) = &sema.entity(id).kind
                        && v.written_arguments.is_some()
                    {
                        let partial = v.parameters.as_ref().is_some_and(|p| !p.is_empty());
                        let primary = sema.scopes[&scope].names.get(&spelled).and_then(|ids| {
                            ids.iter().copied().find(|i| {
                                matches!(&sema.entity(*i).kind,
                                    EntityKind::Variable(v) if v.parameters.is_some() && v.written_arguments.is_none())
                            })
                        });
                        if let Some(t) = primary {
                            let set = sema.specializations.entry(t).or_default();
                            if partial {
                                set.partial.push(id);
                            } else {
                                set.explicit.push(id);
                            }
                            first.get_or_insert(id);
                            continue;
                        }
                    }
                    sema.scopes
                        .get_mut(&scope)
                        .expect("a scope")
                        .add(&spelled, id);
                    first.get_or_insert(id);
                }
                first
            }
            DeclarationKind::StaticAssert(tokens) => Some(new(
                sema,
                EntityKind::StaticAssert(tokens),
                Rc::from(""),
                parent,
                Some(at),
                attributes,
            )),
            DeclarationKind::Access(access) => Some(new(
                sema,
                EntityKind::Access(access),
                Rc::from(""),
                parent,
                Some(at),
                attributes,
            )),
            DeclarationKind::Friend(inner) => {
                let id = new(
                    sema,
                    EntityKind::Friend,
                    Rc::from(""),
                    parent,
                    Some(at),
                    attributes,
                );
                // A friend class defined in place is still declared.
                if let DeclarationKind::Simple { ty, .. } = &inner.kind
                    && let TypeName::Defined(d) = ty
                {
                    self.typed += 1;
                    self.declare(sema, (**d).clone(), parent, scope, None);
                    self.typed -= 1;
                }
                Some(id)
            }
            DeclarationKind::Concept { name, constraint } => {
                let id = new(
                    sema,
                    EntityKind::Concept,
                    name.clone(),
                    parent,
                    Some(at + 1),
                    attributes,
                );
                let parameters: Rc<[EntityId]> = parameters.clone().unwrap_or_default().into();
                for p in parameters.iter() {
                    sema.entity_mut(*p).parent = Some(id);
                }
                sema.concepts.insert(id, (parameters, constraint));
                sema.scopes.get_mut(&scope).expect("a scope").add(&name, id);
                Some(id)
            }
            DeclarationKind::Pack(tokens) => {
                self.pragma_pack(sema, tokens);
                None
            }
            DeclarationKind::DeductionGuide {
                template,
                ty,
                at: guide_at,
            } => {
                // A function template named for the class template it
                // deduces, which only class template argument deduction
                // looks up: its result is the class it deduces.
                let name = super::class_deduction::guide_name(&template);
                let id = new(
                    sema,
                    EntityKind::Function(Box::new(Function {
                        kind: FunctionKind::Free,
                        ty: Rc::new(ty),
                        definition: Definition::None,
                        is_static: false,
                        is_virtual: false,
                        constexpr: false,
                        parameters: parameters.clone(),
                        asm_label: None,
                        trailing_requires: None,
                    })),
                    name.clone(),
                    parent,
                    Some(guide_at),
                    attributes,
                );
                sema.scopes.get_mut(&scope).expect("a scope").add(&name, id);
                Some(id)
            }
            DeclarationKind::Asm(_) | DeclarationKind::Empty => None,
        }
    }

    /// Declares the class an alias's type defines in place, if it does.
    fn declare_defined_in(&mut self, sema: &mut Sema, alias: EntityId, scope: EntityId) {
        let ty = match &sema.entity(alias).kind {
            EntityKind::Alias(a) => a.ty.clone(),
            _ => return,
        };
        if let TypeName::Defined(d) = strip_qualifiers(&ty) {
            let parent = sema.entity(alias).parent.unwrap_or(EntityId::UNIT);
            self.typed += 1;
            self.declare(sema, (**d).clone(), parent, scope, None);
            self.typed -= 1;
        }
    }

    fn parameters(
        &mut self,
        sema: &mut Sema,
        written: Vec<TemplateParameter>,
        parent: EntityId,
    ) -> Vec<EntityId> {
        template_parameter_entities(sema, written, parent)
    }

    fn record(
        &mut self,
        sema: &mut Sema,
        parts: RecordParts,
        parent: EntityId,
        scope: EntityId,
        parameters: Option<Vec<EntityId>>,
    ) -> Option<EntityId> {
        let RecordParts {
            kind,
            name,
            bases,
            members,
            final_,
            at,
            attributes,
        } = parts;
        // Where a qualified name (`class A::B { ... }`) puts it.
        let written_in = parent;
        let mut outer = false;
        let (parent, scope) = match &name {
            Some(n) if n.parts.len() > 1 || n.global => {
                let prefix = Name {
                    global: n.global,
                    parts: n.parts[..n.parts.len() - 1].to_vec(),
                };
                match sema.find_scope_entity(&prefix, parent) {
                    Some(p) => {
                        // `template <class T> struct A<T>::B`: the header
                        // is the enclosing template's.
                        outer = prefix.last().arguments.is_some()
                            && n.last().arguments.is_none()
                            && sema.is_class_template(p);
                        (p, sema.scope_key(p))
                    }
                    None => (parent, scope),
                }
            }
            _ => (parent, scope),
        };
        let (parameters, header) = if outer {
            (None, parameters)
        } else {
            (parameters, None)
        };
        let (spelled, name_at, written) = match &name {
            Some(n) => (identifier(n), n.last().at, n.last().arguments.clone()),
            None => (Rc::from(""), at, None),
        };
        let is_template = parameters.as_ref().is_some_and(|p| !p.is_empty());
        let specialization = written.is_some();
        let defined = members.is_some();
        let id = new(
            sema,
            EntityKind::Unit,
            spelled.clone(),
            parent,
            Some(name_at),
            attributes,
        );
        sema.defined_at.insert(at, id);
        if parent != written_in {
            sema.lexical.insert(id, written_in);
        }
        if let Some(header) = header {
            sema.outer_parameters.insert(id, header);
        }
        // The class's first declaration, which names it.
        let template = if specialization {
            sema.scopes
                .get(&scope)
                .and_then(|t| t.names.get(&spelled))
                .and_then(|ids| ids.iter().copied().find(|i| sema.is_class_template(*i)))
                .or_else(|| sema.find_class_template(&spelled, parent))
        } else {
            None
        };
        let first = if specialization {
            id
        } else {
            sema.scopes
                .get(&scope)
                .and_then(|t| t.names.get(&spelled))
                .and_then(|ids| {
                    ids.iter().copied().find(|i| {
                        sema.record(*i)
                            .is_some_and(|r| r.written_arguments.is_none() && r.template.is_none())
                    })
                })
                .unwrap_or(id)
        };
        let record = Record {
            kind,
            bases: Rc::from(bases),
            defined,
            pack: if defined { self.pack } else { None },
            parameters: if specialization && !is_template {
                None
            } else {
                parameters.clone().filter(|p| !p.is_empty())
            },
            written_arguments: written.map(Rc::from),
            template,
            arguments: None,
            instance_of: None,
            env: None,
            instantiated: true,
            first,
            final_,
            friend_declarations: vec![],
        };
        sema.entity_mut(id).kind = EntityKind::Record(Box::new(record));
        if specialization {
            if let Some(t) = template {
                let set = sema.specializations.entry(t).or_default();
                if is_template {
                    set.partial.push(id);
                } else {
                    set.explicit.push(id);
                }
            }
        } else if !spelled.is_empty() {
            sema.scopes
                .get_mut(&scope)
                .expect("a scope")
                .add(&spelled, id);
        }
        let Some(members) = members else {
            return Some(id);
        };
        if !specialization {
            sema.definitions.insert(first, id);
        }
        sema.scopes.insert(id, Default::default());
        for m in members {
            self.declare(sema, m, id, id, None);
        }
        if spelled.is_empty() {
            // An anonymous struct or union: its members are found in the
            // enclosing class, which holds it as an unnamed field.
            let names: Vec<(Rc<str>, Vec<EntityId>)> = sema.scopes[&id]
                .names
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (n, ids) in names {
                for i in ids {
                    sema.scopes.get_mut(&scope).expect("a scope").add(&n, i);
                }
            }
        }
        Some(id)
    }

    fn pragma_pack(&mut self, sema: &Sema, tokens: crate::syntax::Tokens) {
        let words: Vec<&str> = sema.tokens[tokens]
            .iter()
            .map(|t| &*t.text)
            .filter(|t| !matches!(*t, "(" | ")" | ","))
            .collect();
        let number = words.iter().find_map(|w| w.parse::<u64>().ok());
        match words.first().copied() {
            Some("push") => {
                self.pack_stack.push(self.pack);
                if let Some(n) = number {
                    self.pack = Some(n);
                }
            }
            Some("pop") => {
                self.pack = self.pack_stack.pop().unwrap_or(None);
            }
            Some("show") => {}
            Some(_) => self.pack = number,
            None => self.pack = None,
        }
    }
}

impl Builder {
    /// A function defined out of the class or namespace that declares it
    /// (`int X::f() { ... }`): an entity of the definition alone, outside
    /// its scope's members, kept for [`Sema::attach_definitions`].
    fn out_of_class(
        &mut self,
        sema: &mut Sema,
        name: &Name,
        d: &crate::syntax::Declarator,
        written_in: EntityId,
        parameters: Option<Vec<EntityId>>,
    ) {
        let prefix = Name {
            global: name.global,
            parts: name.parts[..name.parts.len() - 1].to_vec(),
        };
        let Some(p) = sema.find_scope_entity(&prefix, written_in) else {
            return;
        };
        let owner = sema.definition(p).unwrap_or(p);
        // The headers, outermost first: one for each class template the
        // name goes through, and then, when there is one more, the
        // function's own.
        let classes = prefix
            .parts
            .iter()
            .filter(|p| p.arguments.is_some())
            .count();
        let mut headers = std::mem::take(&mut self.outer_headers);
        headers.extend(parameters);
        // A member of a specialization (`template <> int A<int>::f()`,
        // `template <class T> int A<T*>::f()`) is not the primary
        // template's member. An explicit specialization's goes to the
        // class its name names once all is declared; a partial
        // specialization's is not attached yet, so that its calls stay
        // without a definition rather than run the wrong one.
        let templated = prefix.parts.iter().filter_map(|p| p.arguments.as_ref());
        let specialized = headers.len() < classes
            || templated
                .zip(&headers)
                .any(|(args, header)| !names_header(sema, args, header));
        if specialized && headers.iter().take(classes).any(|h| !h.is_empty()) {
            return;
        }
        let own = if headers.len() > classes {
            headers.pop()
        } else {
            None
        };
        let header: Vec<EntityId> = headers.into_iter().flatten().collect();
        let header = (!header.is_empty()).then_some(header);
        let in_record = matches!(sema.entity(owner).kind, EntityKind::Record(_));
        let kind = match &name.last().name {
            UnqualifiedName::Destructor(_) => FunctionKind::Destructor,
            UnqualifiedName::Conversion(_) => FunctionKind::Conversion,
            UnqualifiedName::Identifier(i) if in_record && **i == *sema.entity(owner).name => {
                FunctionKind::Constructor
            }
            _ if in_record => FunctionKind::Method,
            _ => FunctionKind::Free,
        };
        let ty = match (&name.last().name, &d.ty) {
            (UnqualifiedName::Conversion(target), TypeName::Function(ft)) => {
                let mut ft = ft.clone();
                ft.result = (**target).clone();
                TypeName::Function(ft)
            }
            _ => d.ty.clone(),
        };
        let id = sema.push(Entity {
            kind: EntityKind::Function(Box::new(Function {
                kind,
                ty: Rc::new(ty),
                definition: d.definition.clone(),
                is_static: false,
                is_virtual: false,
                constexpr: false,
                parameters: own.clone(),
                asm_label: d.asm_label.as_deref().map(Rc::from),
                trailing_requires: d.trailing_requires.clone(),
            })),
            name: spelling(name),
            parent: Some(owner),
            at: Some(name.last().at),
            attributes: Rc::from(d.attributes.clone()),
            children: vec![],
            pattern: None,
        });
        for q in own.iter().flatten() {
            sema.entity_mut(*q).parent = Some(id);
        }
        if let Some(header) = header {
            sema.outer_parameters.insert(id, header);
        }
        if owner != written_in {
            sema.lexical.insert(id, written_in);
        }
        if specialized {
            sema.specialized_members.push((id, prefix, written_in));
        } else {
            sema.out_of_class.push(id);
        }
    }
}

/// A variable defined outside the class or namespace that declares it
/// (`int A::n = 1;`): the declaration gets its initializer, and an array
/// declared without a bound its bound.
/// The scope of the variable template whose specialization the
/// qualified `name` declares, and the entity it is: the template's
/// namespace or class, as `(parent, scope)`.
fn variable_template_scope(
    sema: &mut Sema,
    name: &Name,
    written_in: EntityId,
) -> Option<(EntityId, EntityId)> {
    let prefix = Name {
        global: name.global,
        parts: name.parts[..name.parts.len() - 1].to_vec(),
    };
    if prefix.parts.iter().any(|p| p.arguments.is_some()) {
        return None;
    }
    let p = sema.find_scope_entity(&prefix, written_in)?;
    let p = sema.definition(p).unwrap_or(p);
    let scope = sema.scope_key(p);
    let spelled = spelling(name);
    let primary = sema
        .scopes
        .get(&scope)?
        .names
        .get(&spelled)?
        .iter()
        .any(|i| {
            matches!(&sema.entity(*i).kind,
            EntityKind::Variable(v) if v.parameters.is_some() && v.written_arguments.is_none())
        });
    primary.then_some((p, scope))
}

fn out_of_class_variable(
    sema: &mut Sema,
    name: &Name,
    d: &crate::syntax::Declarator,
    written_in: EntityId,
    extern_: bool,
) {
    let prefix = Name {
        global: name.global,
        parts: name.parts[..name.parts.len() - 1].to_vec(),
    };
    if prefix.parts.iter().any(|p| p.arguments.is_some()) {
        return;
    }
    let Some(p) = sema.find_scope_entity(&prefix, written_in) else {
        return;
    };
    let owner = sema.definition(p).unwrap_or(p);
    let member = spelling(name);
    let declared = sema
        .lookup_in(owner, &member)
        .into_iter()
        .find(|e| matches!(sema.entity(*e).kind, EntityKind::Variable(_)));
    let Some(decl) = declared else {
        return;
    };
    if let EntityKind::Variable(v) = &mut sema.entity_mut(decl).kind {
        // `extern int N::n;` redeclares it, maybe with its bound; it
        // defines nothing.
        if !extern_ || d.initializer.is_some() {
            v.defined_outside = Some(name.last().at);
        }
        if d.initializer.is_some() {
            v.initializer = d.initializer.clone();
        }
        // Only the bound: the element's type as the declaration wrote it,
        // where its names mean what they meant there.
        if let (TypeName::Array(element, None), TypeName::Array(_, Some(bound))) = (&*v.ty, &d.ty) {
            v.ty = Rc::new(TypeName::Array(element.clone(), Some(bound.clone())));
        }
    }
}

fn new(
    sema: &mut Sema,
    kind: EntityKind,
    name: Rc<str>,
    parent: EntityId,
    at: Option<usize>,
    attributes: Rc<[Attribute]>,
) -> EntityId {
    let id = sema.push(Entity {
        kind,
        name,
        parent: Some(parent),
        at,
        attributes,
        children: vec![],
        pattern: None,
    });
    sema.entity_mut(parent).children.push(id);
    id
}

fn strip_qualifiers(ty: &TypeName) -> &TypeName {
    match ty {
        TypeName::Qualified(_, inner) => strip_qualifiers(inner),
        other => other,
    }
}

/// A name's last identifier.
fn identifier(name: &Name) -> Rc<str> {
    match &name.last().name {
        UnqualifiedName::Identifier(i) => i.clone(),
        _ => Rc::from(""),
    }
}

/// How a declared name is spelled: `f`, `operator+`, `~X`.
pub(crate) fn spelling(name: &Name) -> Rc<str> {
    match &name.last().name {
        UnqualifiedName::Identifier(i) => i.clone(),
        UnqualifiedName::Operator(o) => Rc::from(o.function_name()),
        UnqualifiedName::Literal(l) => Rc::from(format!("operator\"\"{l}")),
        UnqualifiedName::Destructor(d) => Rc::from(format!("~{d}")),
        UnqualifiedName::Conversion(_) => Rc::from("operator"),
        UnqualifiedName::Decltype(_) => Rc::from(""),
    }
}

/// The identifiers of a using-declaration's name.
/// Whether a using-declaration is `using Base::Base;`, which inherits
/// constructors and names nothing.
pub(crate) fn inherits_constructors(sema: &Sema, id: EntityId) -> bool {
    let EntityKind::Using(d) = &sema.entity(id).kind else {
        return false;
    };
    let parts: Vec<Rc<str>> = d
        .name
        .parts
        .iter()
        .map(|p| match &p.name {
            UnqualifiedName::Identifier(i) => i.clone(),
            _ => Rc::from(""),
        })
        .collect();
    parts.len() >= 2 && parts[parts.len() - 2] == parts[parts.len() - 1]
}

/// Whether the arguments `args` of a class template's name are the
/// parameters of `header`, in order: the template itself, not a
/// specialization of it.
fn names_header(
    sema: &Sema,
    args: &[crate::syntax::TemplateArgument],
    header: &[EntityId],
) -> bool {
    use crate::syntax::TemplateArgument;
    fn named(sema: &Sema, arg: &TemplateArgument) -> Option<Rc<str>> {
        match arg {
            TemplateArgument::Type(TypeName::Named(n))
                if n.parts.len() == 1 && !n.global && n.parts[0].arguments.is_none() =>
            {
                match &n.parts[0].name {
                    UnqualifiedName::Identifier(i) => Some(i.clone()),
                    _ => None,
                }
            }
            TemplateArgument::Expression(r) if r.len() == 1 => {
                Some(sema.tokens[r.start].text.clone())
            }
            TemplateArgument::Pack(inner) => named(sema, inner),
            _ => None,
        }
    }
    args.len() == header.len()
        && args
            .iter()
            .zip(header)
            .all(|(a, p)| named(sema, a).is_some_and(|n| *n == *sema.entity(*p).name))
}

/// The entities for a template's parameters as written, declared in
/// `parent`.
pub(crate) fn template_parameter_entities(
    sema: &mut Sema,
    written: Vec<TemplateParameter>,
    parent: EntityId,
) -> Vec<EntityId> {
    let mut out = vec![];
    for (index, p) in written.into_iter().enumerate() {
        let name = p.name().cloned().unwrap_or_else(|| Rc::from(""));
        let at = p.at();
        let constraint = match &p {
            TemplateParameter::Type { constraint, .. } => constraint.clone(),
            _ => None,
        };
        let param = match p {
            TemplateParameter::Type { pack, default, .. } => Parameter {
                kind: ParameterKind::Type,
                index,
                pack,
                ty: None,
                default_type: default.map(Rc::new),
                default_value: None,
                default_template: None,
            },
            TemplateParameter::Value {
                ty, pack, default, ..
            } => Parameter {
                kind: ParameterKind::Value,
                index,
                pack,
                ty: Some(Rc::new(ty)),
                default_type: None,
                default_value: default,
                default_template: None,
            },
            TemplateParameter::Template { pack, default, .. } => Parameter {
                kind: ParameterKind::Template,
                index,
                pack,
                ty: None,
                default_type: None,
                default_value: None,
                default_template: default.map(Rc::new),
            },
        };
        let id = new(
            sema,
            EntityKind::TemplateParameter(Box::new(param)),
            name,
            parent,
            Some(at),
            Rc::from(Vec::<Attribute>::new()),
        );
        if let Some(c) = constraint {
            sema.type_constraints.insert(id, c);
        }
        out.push(id);
    }
    out
}
