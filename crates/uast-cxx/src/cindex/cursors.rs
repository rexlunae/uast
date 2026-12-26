//! What libclang answers about a cursor.

use std::rc::Rc;

use super::{Cursor, CursorKind, Location, TranslationUnit};
use crate::TokenKind;
use crate::sema::{Arg, EntityId, EntityKind, FunctionKind, ParameterKind, Type, TypeId, Value};
use crate::syntax::{Definition, RecordKind, TemplateArgument, TypeName, UnqualifiedName};

impl TranslationUnit {
    /// What a cursor is.
    pub fn kind(&self, c: Cursor) -> CursorKind {
        match c {
            Cursor::Unit => CursorKind::TranslationUnit,
            Cursor::Base { .. } => CursorKind::CxxBaseSpecifier,
            Cursor::Attribute { .. } => CursorKind::AnnotateAttr,
            Cursor::Macro(_) => CursorKind::MacroDefinition,
            Cursor::Reference { .. } => CursorKind::DeclRefExpr,
            Cursor::Entity(e) => self.entity_kind(e),
        }
    }

    fn entity_kind(&self, e: EntityId) -> CursorKind {
        match &self.sema.entity(e).kind {
            EntityKind::Unit => CursorKind::TranslationUnit,
            EntityKind::Namespace { .. } => CursorKind::Namespace,
            EntityKind::Linkage(_) => CursorKind::LinkageSpec,
            EntityKind::Record(r) => match (&r.parameters, &r.written_arguments) {
                (Some(_), None) => CursorKind::ClassTemplate,
                (Some(_), Some(_)) => CursorKind::ClassTemplatePartialSpecialization,
                _ => match r.kind {
                    RecordKind::Struct => CursorKind::StructDecl,
                    RecordKind::Class => CursorKind::ClassDecl,
                    RecordKind::Union => CursorKind::UnionDecl,
                },
            },
            EntityKind::Enumeration(_) => CursorKind::EnumDecl,
            EntityKind::Enumerator { .. } => CursorKind::EnumConstantDecl,
            EntityKind::Alias(a) => match (a.using, &a.parameters) {
                (_, Some(_)) => CursorKind::TypeAliasTemplateDecl,
                (true, None) => CursorKind::TypeAliasDecl,
                (false, None) => CursorKind::TypedefDecl,
            },
            EntityKind::Field(_) => CursorKind::FieldDecl,
            // A variable template and its specializations are declarations
            // libclang does not expose.
            EntityKind::Variable(v) => match (&v.parameters, &v.written_arguments) {
                (None, None) => CursorKind::VarDecl,
                _ => CursorKind::UnexposedDecl,
            },
            EntityKind::Function(f) => match (f.parameters.is_some(), f.kind) {
                (true, _) => CursorKind::FunctionTemplate,
                (false, FunctionKind::Free) => CursorKind::FunctionDecl,
                (false, FunctionKind::Method) => CursorKind::CxxMethod,
                (false, FunctionKind::Constructor) => CursorKind::Constructor,
                (false, FunctionKind::Destructor) => CursorKind::Destructor,
                (false, FunctionKind::Conversion) => CursorKind::ConversionFunction,
            },
            EntityKind::TemplateParameter(p) => match p.kind {
                ParameterKind::Type => CursorKind::TemplateTypeParameter,
                ParameterKind::Value => CursorKind::TemplateNonTypeParameter,
                ParameterKind::Template => CursorKind::TemplateTemplateParameter,
            },
            EntityKind::Using(_) => CursorKind::UsingDeclaration,
            EntityKind::UsingDirective(_) => CursorKind::UsingDirective,
            EntityKind::UsingEnum(_) => CursorKind::UnexposedDecl,
            EntityKind::NamespaceAlias(_) => CursorKind::NamespaceAlias,
            EntityKind::StaticAssert(_) => CursorKind::StaticAssert,
            EntityKind::Friend => CursorKind::FriendDecl,
            EntityKind::Access(_) => CursorKind::CxxAccessSpecDecl,
            EntityKind::Concept => CursorKind::ConceptDecl,
            EntityKind::Block => CursorKind::UnexposedDecl,
        }
    }

    /// A cursor's name: a declaration's, an unnamed class's place
    /// (`(anonymous struct at file:line:col)`), an annotation's text.
    pub fn spelling(&mut self, c: Cursor) -> String {
        match c {
            Cursor::Unit => self.spelling.clone(),
            Cursor::Entity(e) => self.entity_spelling(e),
            Cursor::Base { record, index } => match self.base_type(record, index) {
                Some(t) => self.sema.spelling(t),
                None => String::new(),
            },
            Cursor::Attribute { entity, index } => {
                let attributes = self.annotations(entity);
                let Some(tokens) = attributes
                    .get(index as usize)
                    .and_then(|a| a.arguments.clone())
                else {
                    return String::new();
                };
                // The first argument, a string literal, without its quotes.
                let mut out = String::new();
                for t in &self.sema.tokens[tokens] {
                    if t.is(",") {
                        break;
                    }
                    if t.kind == TokenKind::String {
                        out.push_str(unquote(&t.text));
                    }
                }
                out
            }
            Cursor::Macro(i) => self
                .macros
                .get(i as usize)
                .map(|m| m.name.to_string())
                .unwrap_or_default(),
            Cursor::Reference { at, .. } => self
                .sema
                .tokens
                .get(at as usize)
                .map(|t| t.text.to_string())
                .unwrap_or_default(),
        }
    }

    fn entity_spelling(&mut self, e: EntityId) -> String {
        let name = self.sema.entity(e).name.clone();
        if let EntityKind::Function(f) = &self.sema.entity(e).kind {
            return self.function_spelling(e, f.kind, &name);
        }
        if !name.is_empty() {
            return name.to_string();
        }
        if let Some(name) = self.typedef_name(e) {
            return name.to_string();
        }
        let what = match &self.sema.entity(e).kind {
            EntityKind::Record(r) => match r.kind {
                RecordKind::Union => "union",
                RecordKind::Struct => "struct",
                RecordKind::Class => "class",
            },
            EntityKind::Enumeration(_) => "enum",
            EntityKind::Field(_) => {
                // An anonymous member is named as its class's type is.
                return match self.anonymous_record(e) {
                    Some(r) => {
                        let t = self.sema.type_of_entity(r);
                        self.sema.spelling(t)
                    }
                    None => String::new(),
                };
            }
            _ => return String::new(),
        };
        let how = if self.anonymous_member(e) {
            "anonymous"
        } else {
            "unnamed"
        };
        let place = match self.sema.entity(e).at.and_then(|at| {
            let t = self.sema.tokens.get(at)?;
            Some((t.file, t.at))
        }) {
            Some((file, offset)) => match self.location(file, offset) {
                Some(Location {
                    file: Some(f),
                    line,
                    column,
                    ..
                }) => format!(
                    "{}:{line}:{column}",
                    self.file_name(f)
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                ),
                _ => String::new(),
            },
            None => String::new(),
        };
        format!("({how} {what} at {place})")
    }

    /// A function's name as clang spells it: `operator new`, `operator
    /// int` (the canonical type a conversion makes), and a class
    /// template's constructors and destructor with its parameters
    /// (`X<T, N>`, `~X<T, N>`).
    fn function_spelling(&mut self, e: EntityId, kind: FunctionKind, name: &str) -> String {
        match kind {
            FunctionKind::Conversion => {
                let result = match self.sema.entity(e).kind.clone() {
                    EntityKind::Function(f) => match &*f.ty {
                        TypeName::Function(ft) => {
                            let ctx = self.sema.context_of(e);
                            let t = self.sema.resolve_type(&ft.result, &ctx);
                            let c = self.canonical_type(t);
                            Some(self.canonical_spelling(c))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                match result {
                    Some(r) => format!("operator {r}"),
                    None => name.to_string(),
                }
            }
            FunctionKind::Constructor | FunctionKind::Destructor => {
                let parameters =
                    self.sema
                        .entity(e)
                        .parent
                        .and_then(|p| match &self.sema.entity(p).kind {
                            EntityKind::Record(r) if r.written_arguments.is_none() => {
                                r.parameters.clone()
                            }
                            _ => None,
                        });
                match parameters {
                    Some(ps) if !ps.is_empty() => {
                        let names: Vec<String> = ps
                            .iter()
                            .map(|p| {
                                let entity = self.sema.entity(*p);
                                let name = match &entity.kind {
                                    EntityKind::TemplateParameter(tp) if entity.name.is_empty() => {
                                        format!("type-parameter-0-{}", tp.index)
                                    }
                                    _ => entity.name.to_string(),
                                };
                                match &entity.kind {
                                    EntityKind::TemplateParameter(tp) if tp.pack => {
                                        format!("{name}...")
                                    }
                                    _ => name,
                                }
                            })
                            .collect();
                        format!("{name}<{}>", names.join(", "))
                    }
                    _ => name.to_string(),
                }
            }
            _ => match name.strip_prefix("operator") {
                Some(rest) if rest.starts_with(|c: char| c.is_ascii_alphabetic()) => {
                    format!("operator {rest}")
                }
                _ => name.to_string(),
            },
        }
    }

    /// The name an unnamed class or enumeration takes from the typedef
    /// declaring it (`typedef struct { ... } S;`), as clang names it for
    /// linkage.
    pub(crate) fn typedef_name(&mut self, e: EntityId) -> Option<Rc<str>> {
        if !matches!(
            self.sema.entity(e).kind,
            EntityKind::Record(_) | EntityKind::Enumeration(_)
        ) {
            return None;
        }
        let parent = self.sema.entity(e).parent?;
        let siblings = &self.sema.entity(parent).children;
        let i = siblings.iter().position(|s| *s == e)?;
        let next = *siblings.get(i + 1)?;
        if !matches!(self.sema.entity(next).kind, EntityKind::Alias(_)) {
            return None;
        }
        let mut t = self.underlying_typedef_type(Cursor::Entity(next))?;
        loop {
            match self.sema.ty(t).clone() {
                Type::Elaborated { named, .. } => t = named,
                Type::Record(r) | Type::Enum(r) if r == e => {
                    return Some(self.sema.entity(next).name.clone());
                }
                _ => return None,
            }
        }
    }

    /// Whether an unnamed class is an anonymous member: one with no
    /// declarator, held as an unnamed field of the class it is in.
    fn anonymous_member(&self, e: EntityId) -> bool {
        let Some(parent) = self.sema.entity(e).parent else {
            return false;
        };
        let siblings = &self.sema.entity(parent).children;
        let Some(i) = siblings.iter().position(|s| *s == e) else {
            return false;
        };
        siblings.get(i + 1).is_some_and(|f| {
            let f = self.sema.entity(*f);
            matches!(f.kind, EntityKind::Field(_))
                && f.name.is_empty()
                && f.at == self.sema.entity(e).at
        })
    }

    /// The anonymous class an unnamed field holds.
    pub(crate) fn anonymous_record(&self, field: EntityId) -> Option<EntityId> {
        let parent = self.sema.entity(field).parent?;
        let siblings = &self.sema.entity(parent).children;
        let i = siblings.iter().position(|s| *s == field)?;
        let r = *siblings.get(i.checked_sub(1)?)?;
        (self.sema.record(r).is_some() && self.sema.entity(r).at == self.sema.entity(field).at)
            .then_some(r)
    }

    /// The attributes of a declaration libclang shows as cursors: its
    /// `annotate` ones.
    fn annotations(&self, e: EntityId) -> Vec<crate::syntax::Attribute> {
        self.sema
            .entity(e)
            .attributes
            .iter()
            .filter(|a| &*a.name == "annotate" || &*a.name == "__annotate__")
            .cloned()
            .collect()
    }

    /// Where a cursor is.
    pub fn cursor_location(&mut self, c: Cursor) -> Option<Location> {
        match c {
            Cursor::Unit => None,
            Cursor::Entity(e) => {
                let entity = self.sema.entity(e);
                let mut at = entity.at?;
                match &entity.kind {
                    // A namespace is where its name is (`namespace a::b`
                    // has one for each).
                    EntityKind::Namespace { .. } if !entity.name.is_empty() => {
                        let tokens = &self.sema.tokens;
                        if let Some(i) =
                            (at..tokens.len().min(at + 8)).find(|i| tokens[*i].text == entity.name)
                        {
                            at = i;
                        }
                    }
                    // An alias template is where its `using` is.
                    EntityKind::Alias(a)
                        if a.parameters.is_some()
                            && at > 0
                            && &*self.sema.tokens[at - 1].text == "using" =>
                    {
                        at -= 1;
                    }
                    _ => {}
                }
                self.token_location(at)
            }
            Cursor::Base { record, index } => {
                let at = self.base_at(record, index)?;
                self.token_location(at)
            }
            Cursor::Attribute { entity, index } => {
                let at = self.annotations(entity).get(index as usize)?.at;
                self.token_location(at)
            }
            Cursor::Macro(i) => {
                let m = self.macros.get(i as usize)?;
                let (file, offset) = (crate::FileId(m.file), m.offset);
                self.location(file, offset)
            }
            Cursor::Reference { at, .. } => self.token_location(at as usize),
        }
    }

    /// The token a base specifier's type begins at, as written in the
    /// class (or the pattern a specialization was made from).
    fn base_at(&self, record: EntityId, index: u32) -> Option<usize> {
        // A made specialization's bases are its pattern's, as written there.
        let written = &self.sema.record(record)?.bases;
        let base = if written.iter().any(|b| b.pack) {
            let before = written.iter().take_while(|b| !b.pack).count();
            written.get((index as usize).min(before))?
        } else {
            written.get(index as usize)?
        };
        let part = base.name.parts.first()?;
        Some(if base.name.global {
            part.at.saturating_sub(1)
        } else {
            part.at
        })
    }

    /// A cursor's children, in the order libclang visits them: a
    /// declaration's annotations, then a template's parameters, a class's
    /// bases, and its members as written; the unit's macro definitions
    /// (with [`TranslationUnit::detailed`]) before its declarations.
    pub fn children(&mut self, c: Cursor) -> Vec<Cursor> {
        let e = match c {
            Cursor::Unit => {
                let shown = if self.detailed { self.macros.len() } else { 0 };
                let mut out: Vec<Cursor> = (0..shown as u32).map(Cursor::Macro).collect();
                out.extend(self.members(EntityId::UNIT));
                return out;
            }
            Cursor::Entity(e) => e,
            _ => return vec![],
        };
        let mut out: Vec<Cursor> = (0..self.annotations(e).len() as u32)
            .map(|index| Cursor::Attribute { entity: e, index })
            .collect();
        let parameters = match &self.sema.entity(e).kind {
            EntityKind::Record(r) => r.parameters.clone(),
            EntityKind::Function(f) => f.parameters.clone(),
            EntityKind::Alias(a) => a.parameters.clone(),
            EntityKind::Variable(v) => v.parameters.clone(),
            _ => None,
        };
        out.extend(
            parameters
                .unwrap_or_default()
                .into_iter()
                .map(Cursor::Entity),
        );
        match self.sema.entity(e).kind.clone() {
            // libclang does not visit what a template made.
            EntityKind::Record(r) if r.instance_of.is_some() && r.written_arguments.is_none() => {
                return vec![];
            }
            EntityKind::Record(r) => {
                if r.defined || r.instance_of.is_some() {
                    self.sema.instantiate_members(e);
                    let n = self.sema.bases(e).len() as u32;
                    out.extend((0..n).map(|index| Cursor::Base { record: e, index }));
                }
                out.extend(self.members(e));
            }
            EntityKind::Namespace { .. } | EntityKind::Linkage(_) | EntityKind::Enumeration(_) => {
                out.extend(self.members(e))
            }
            EntityKind::Field(_) | EntityKind::Alias(_) | EntityKind::Variable(_) => {
                out.extend(self.references(e).iter().copied())
            }
            _ => {}
        }
        out
    }

    /// The declarations written inside a declaration, as cursors: its
    /// children but for template parameters (shown under their template)
    /// and the unnamed fields anonymous classes are held as.
    fn members(&self, e: EntityId) -> Vec<Cursor> {
        let mut out: Vec<EntityId> = self
            .sema
            .entity(e)
            .children
            .iter()
            .copied()
            .filter(|m| {
                let entity = self.sema.entity(*m);
                !self.sema.lexical.contains_key(m)
                    && match &entity.kind {
                        EntityKind::TemplateParameter(_) => false,
                        EntityKind::Field(_) => !entity.name.is_empty(),
                        _ => true,
                    }
            })
            .collect();
        // Those written here but declared elsewhere, in their place.
        if let Some(written) = self.written_in.get(&e) {
            out.extend(written.iter().copied());
            out.sort_by_key(|m| self.sema.entity(*m).at.unwrap_or(0));
        }
        out.into_iter().map(Cursor::Entity).collect()
    }

    /// The names in a declaration's type's expressions (template
    /// arguments, array bounds) that refer to constants, variables or
    /// value template parameters, in the order written.
    pub(crate) fn references(&mut self, e: EntityId) -> Rc<[Cursor]> {
        if let Some(r) = self.references.get(&e) {
            return r.clone();
        }
        let ty = match &self.sema.entity(e).kind {
            EntityKind::Field(f) => Some(f.ty.clone()),
            EntityKind::Alias(a) => Some(a.ty.clone()),
            EntityKind::Variable(v) => Some(v.ty.clone()),
            _ => None,
        };
        let mut ranges = vec![];
        if let Some(ty) = ty {
            expressions_in(&ty, &mut ranges);
        }
        let ctx = self.sema.context_of(e);
        let mut out = vec![];
        for range in ranges {
            let mut i = range.start;
            while i < range.end {
                let t = &self.sema.tokens[i];
                let after_member =
                    i > range.start && matches!(&*self.sema.tokens[i - 1].text, "." | "->");
                if t.kind != TokenKind::Identifier || crate::is_keyword(&t.text) || after_member {
                    i += 1;
                    continue;
                }
                // The whole qualified name: `a::b::c`.
                let start = if i > range.start && self.sema.tokens[i - 1].is("::") {
                    i - 1
                } else {
                    i
                };
                let mut end = i + 1;
                while end + 1 < range.end
                    && self.sema.tokens[end].is("::")
                    && self.sema.tokens[end + 1].kind == TokenKind::Identifier
                {
                    end += 2;
                }
                let last = end - 1;
                if let Some(name) = self.sema.name_in(start..end)
                    && let Some((crate::sema::Found::Entity(found), _)) =
                        self.sema.resolve_name(&name, &ctx)
                {
                    let refers = match &self.sema.entity(found).kind {
                        EntityKind::Enumerator { .. } | EntityKind::Variable(_) => true,
                        EntityKind::TemplateParameter(p) => p.kind == ParameterKind::Value,
                        _ => false,
                    };
                    if refers {
                        out.push(Cursor::Reference {
                            target: found,
                            at: last as u32,
                        });
                    }
                }
                i = end;
            }
        }
        let out: Rc<[Cursor]> = Rc::from(out);
        self.references.insert(e, out.clone());
        out
    }

    /// The scope a declaration is a member of; none for the unit and for
    /// what is not a declaration.
    pub fn semantic_parent(&self, c: Cursor) -> Option<Cursor> {
        match c {
            Cursor::Entity(e) => {
                let mut p = self.sema.entity(e).parent?;
                // A specialization belongs where its template is defined.
                if let Some(r) = self.sema.record(e)
                    && r.written_arguments.is_some()
                    && let Some(t) = r.template
                {
                    let t = self.sema.definition(t).unwrap_or(t);
                    p = self.sema.entity(t).parent.unwrap_or(p);
                }
                Some(if p == EntityId::UNIT {
                    Cursor::Unit
                } else {
                    Cursor::Entity(p)
                })
            }
            _ => None,
        }
    }

    /// The cursor a declaration is written in: its semantic parent,
    /// except for one written outside it (`struct ns::X {};` at file scope,
    /// a specialization written away from its template).
    pub fn lexical_parent(&self, c: Cursor) -> Option<Cursor> {
        match c {
            Cursor::Entity(e) => {
                let p = match self.sema.lexical.get(&e) {
                    Some(p) => *p,
                    None => self.sema.entity(e).parent?,
                };
                Some(if p == EntityId::UNIT {
                    Cursor::Unit
                } else {
                    Cursor::Entity(p)
                })
            }
            _ => self.semantic_parent(c),
        }
    }

    /// The declaration that defines what a cursor declares: a class's or
    /// enumeration's definition, a function's declaration with its body;
    /// the cursor itself for what is its own definition.
    pub fn definition(&mut self, c: Cursor) -> Option<Cursor> {
        let Cursor::Entity(e) = c else {
            return match c {
                Cursor::Macro(_) => Some(c),
                _ => None,
            };
        };
        match self.sema.entity(e).kind.clone() {
            EntityKind::Record(_) | EntityKind::Enumeration(_) => {
                self.sema.definition(e).map(Cursor::Entity)
            }
            EntityKind::Function(f) => {
                if matches!(
                    f.definition,
                    Definition::Body(_) | Definition::Default | Definition::Delete
                ) {
                    return Some(c);
                }
                let linked = self.sema.friend_definition_of(e);
                if linked != e
                    && matches!(
                        &self.sema.entity(linked).kind,
                        EntityKind::Function(h)
                            if matches!(
                                h.definition,
                                Definition::Body(_) | Definition::Default | Definition::Delete
                            )
                    )
                {
                    return Some(Cursor::Entity(linked));
                }
                let key = self.sema.signature(e);
                let candidates = self.sema.overloads(e);
                candidates
                    .into_iter()
                    .find(|g| {
                        matches!(&self.sema.entity(*g).kind, EntityKind::Function(h)
                            if matches!(h.definition, Definition::Body(_) | Definition::Default | Definition::Delete))
                            && self.sema.signature(*g) == key
                    })
                    .map(Cursor::Entity)
            }
            // A declaration only (`extern int a;`) is defined by another
            // declaration of the same variable in its scope, as `int a;`.
            EntityKind::Variable(v) => {
                if self.defines_variable(e) {
                    return Some(c);
                }
                let scope = self.home(e)?;
                let name = self.sema.entity(e).name.clone();
                // Only the scope's own declarations redeclare it: not an
                // inline namespace's members, nor what a using brings in.
                let found = self.sema.lookup_in(scope, &name);
                found
                    .into_iter()
                    .find(|d| {
                        *d != e
                            && self.home(*d) == Some(scope)
                            && matches!(&self.sema.entity(*d).kind, EntityKind::Variable(w)
                                if w.written_arguments == v.written_arguments)
                            && self.defines_variable(*d)
                    })
                    .map(Cursor::Entity)
            }
            EntityKind::Field(_)
            | EntityKind::Enumerator { .. }
            | EntityKind::Alias(_)
            | EntityKind::Namespace { .. }
            | EntityKind::Linkage(_)
            | EntityKind::TemplateParameter(_)
            | EntityKind::NamespaceAlias(_)
            | EntityKind::Concept => Some(c),
            _ => None,
        }
    }

    /// The scope a declaration belongs to, through `extern "C"`, a
    /// namespace reopened being the one first declared.
    fn home(&self, e: EntityId) -> Option<EntityId> {
        let mut scope = self.sema.entity(e).parent?;
        while let EntityKind::Linkage(_) = self.sema.entity(scope).kind {
            scope = self.sema.entity(scope).parent?;
        }
        Some(match self.sema.entity(scope).kind {
            EntityKind::Namespace { first, .. } => first,
            _ => self.sema.definition(scope).unwrap_or(scope),
        })
    }

    /// Whether a variable's declaration defines it: `int a;` and
    /// `static int b;` do; `extern int a;`, `extern "C" int e;` and a static
    /// member declared in its class do not, unless they initialize it.
    fn defines_variable(&self, e: EntityId) -> bool {
        let EntityKind::Variable(v) = &self.sema.entity(e).kind else {
            return false;
        };
        let member = self
            .sema
            .entity(e)
            .parent
            .is_some_and(|p| matches!(self.sema.entity(p).kind, EntityKind::Record(_)));
        v.initializer.is_some() || !(v.is_extern || member && v.is_static)
    }

    /// Whether a cursor is its own definition.
    pub fn is_definition(&mut self, c: Cursor) -> bool {
        self.definition(c) == Some(c)
    }

    /// What a cursor refers to: a reference's declaration, a
    /// declaration itself.
    pub fn referenced(&mut self, c: Cursor) -> Option<Cursor> {
        match c {
            Cursor::Reference { target, .. } => Some(Cursor::Entity(target)),
            Cursor::Base { record, index } => {
                let t = self.base_type(record, index)?;
                self.type_declaration(t)
            }
            Cursor::Entity(_) | Cursor::Macro(_) => Some(c),
            _ => None,
        }
    }

    /// The type of the `index`th base of a class.
    pub(crate) fn base_type(&mut self, record: EntityId, index: u32) -> Option<TypeId> {
        self.sema.bases(record).get(index as usize).copied()
    }

    /// The type a cursor declares or has: a class's, a typedef's, a
    /// field's or variable's, a base's; none for what has no type.
    pub fn cursor_type(&mut self, c: Cursor) -> Option<TypeId> {
        match c {
            Cursor::Base { record, index } => self.base_type(record, index),
            Cursor::Reference { target, .. } => self.cursor_type(Cursor::Entity(target)),
            Cursor::Entity(e) => {
                let ctx = self.sema.context_of(e);
                match self.sema.entity(e).kind.clone() {
                    EntityKind::Record(r) => match (&r.parameters, &r.written_arguments) {
                        (Some(_), None) => None,
                        _ => Some(self.sema.intern(crate::sema::Type::Record(e))),
                    },
                    EntityKind::Enumeration(_) => Some(self.sema.type_of_entity(e)),
                    EntityKind::Enumerator { .. } => {
                        let parent = self.sema.entity(e).parent?;
                        Some(self.sema.type_of_entity(parent))
                    }
                    EntityKind::Alias(a) => match a.parameters {
                        Some(_) => None,
                        None => Some(self.sema.type_of_entity(e)),
                    },
                    EntityKind::Field(f) => {
                        if self.sema.entity(e).name.is_empty()
                            && let Some(r) = self.anonymous_record(e)
                        {
                            return Some(self.sema.type_of_entity(r));
                        }
                        Some(self.sema.resolve_type(&f.ty, &ctx))
                    }
                    EntityKind::Variable(v) => Some(self.sema.resolve_type(&v.ty, &ctx)),
                    EntityKind::Function(f) => Some(self.sema.resolve_type(&f.ty, &ctx)),
                    EntityKind::TemplateParameter(p) => match p.kind {
                        ParameterKind::Type => {
                            Some(self.sema.intern(crate::sema::Type::Parameter(e)))
                        }
                        ParameterKind::Value => {
                            let ty = p.ty.clone()?;
                            Some(self.sema.resolve_type(&ty, &ctx))
                        }
                        ParameterKind::Template => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The type a typedef or alias stands for.
    pub fn underlying_typedef_type(&mut self, c: Cursor) -> Option<TypeId> {
        let Cursor::Entity(e) = c else { return None };
        match self.sema.entity(e).kind.clone() {
            EntityKind::Alias(a) => {
                if a.parameters.is_none()
                    && let Some(t) = self.sema.alias_type(e)
                {
                    return Some(t);
                }
                let ctx = self.sema.context_of(e);
                Some(self.sema.resolve_type(&a.ty, &ctx))
            }
            _ => None,
        }
    }

    /// The integer type an enumeration's values have.
    pub fn enum_type(&mut self, c: Cursor) -> Option<TypeId> {
        let Cursor::Entity(e) = c else { return None };
        let EntityKind::Enumeration(_) = self.sema.entity(e).kind else {
            return None;
        };
        // A fixed underlying type as written (`: int32_t`), else the one
        // the enumerators choose.
        let def = self.sema.definition(e).unwrap_or(e);
        if let EntityKind::Enumeration(en) = self.sema.entity(def).kind.clone()
            && let Some(u) = &en.underlying
        {
            let ctx = self.sema.context_of(def);
            return Some(self.sema.resolve_type(u, &ctx));
        }
        Some(self.sema.enum_underlying(e))
    }

    /// An enumerator's value.
    pub fn enum_value(&mut self, c: Cursor) -> Option<i128> {
        let Cursor::Entity(e) = c else { return None };
        self.sema.enumerator_value(e).ok()?.integer()
    }

    /// The template arguments of a declaration that is a class template's
    /// specialization.
    pub fn cursor_template_arguments(&mut self, c: Cursor) -> Option<Rc<[Arg]>> {
        let Cursor::Entity(e) = c else { return None };
        let r = self.sema.record(e)?;
        if r.parameters.is_some() && r.written_arguments.is_some() {
            return None;
        }
        if let Some(args) = r.arguments.clone() {
            return Some(args);
        }
        let written = r.written_arguments.clone()?;
        let ctx = self.sema.context_of(e);
        let args = self.sema.resolve_arguments(&written, &ctx);
        Some(args.iter().map(|a| self.sema.canonical_arg(a)).collect())
    }

    /// A field's offset in its class, in bits; libclang's negative error
    /// codes when it has none: -1 invalid, -2 incomplete, -3 dependent.
    pub fn field_offset(&mut self, c: Cursor) -> i64 {
        let Cursor::Entity(e) = c else { return -1 };
        if !matches!(self.sema.entity(e).kind, EntityKind::Field(_)) {
            return -1;
        }
        let Some(parent) = self.sema.entity(e).parent else {
            return -1;
        };
        if self.sema.in_template_pattern(parent) {
            return -3;
        }
        let Some(layout) = self.sema.layout(parent) else {
            return -2;
        };
        layout.fields.get(&e).map_or(-1, |o| *o as i64)
    }

    /// The value of a non-type template argument, when it is an integer.
    pub fn argument_value(a: &Arg) -> Option<i128> {
        match a {
            Arg::Value(v) | Arg::Written(v, _) => match v {
                Value::Integer(..) | Value::Null => v.integer(),
                _ => None,
            },
            _ => None,
        }
    }
}

/// The token ranges of expressions in a type as written: template
/// arguments that are expressions, array bounds, `decltype` operands.
fn expressions_in(ty: &TypeName, out: &mut Vec<crate::syntax::Tokens>) {
    let name = |n: &crate::syntax::Name, out: &mut Vec<crate::syntax::Tokens>| {
        for part in &n.parts {
            if let UnqualifiedName::Decltype(t) = &part.name {
                out.push(t.clone());
            }
            for a in part.arguments.iter().flatten() {
                argument(a, out);
            }
        }
    };
    match ty {
        TypeName::Named(n) | TypeName::Elaborated(_, n) => name(n, out),
        TypeName::Decltype(t) | TypeName::Transform(_, t) => out.push(t.clone()),
        TypeName::Qualified(_, i)
        | TypeName::Pointer(i)
        | TypeName::LvalueReference(i)
        | TypeName::RvalueReference(i)
        | TypeName::Pack(i) => expressions_in(i, out),
        TypeName::MemberPointer(n, i) => {
            name(n, out);
            expressions_in(i, out);
        }
        TypeName::Array(i, bound) => {
            expressions_in(i, out);
            out.extend(bound.clone());
        }
        TypeName::Function(f) => {
            expressions_in(&f.result, out);
            for p in &f.parameters {
                expressions_in(&p.ty, out);
            }
        }
        TypeName::Builtin(_) | TypeName::Auto | TypeName::Defined(_) | TypeName::Resolved(_) => {}
    }
}

fn argument(a: &TemplateArgument, out: &mut Vec<crate::syntax::Tokens>) {
    match a {
        TemplateArgument::Type(t) => expressions_in(t, out),
        TemplateArgument::Expression(t) => out.push(t.clone()),
        TemplateArgument::Pack(inner) => argument(inner, out),
    }
}

/// A string literal's text without its quotes and prefix.
fn unquote(s: &str) -> &str {
    let start = s.find('"').map_or(0, |i| i + 1);
    let end = s.rfind('"').filter(|e| *e >= start).unwrap_or(s.len());
    &s[start..end]
}
