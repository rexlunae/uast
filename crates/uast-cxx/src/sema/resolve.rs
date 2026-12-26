//! Types and names as written, read in the scope they were written in.

use std::rc::Rc;

use super::{
    Arg, Builtin, Context, Entity, EntityId, EntityKind, Env, EvalError, Found, ParameterKind,
    Record, Sema, Type, TypeId, Value,
};
use crate::syntax::{
    Name, NamePart, RecordKind, TemplateArgument, Tokens, TypeName, UnqualifiedName,
};
use crate::{Parser, TokenKind};

impl Sema {
    /// The values of template parameters where an entity's own syntax is
    /// read: those of the specialization it is a member of.
    pub fn env_of(&self, e: EntityId) -> Option<Rc<Env>> {
        let mut current = Some(e);
        while let Some(c) = current {
            if let Some(r) = self.record(c)
                && let Some(env) = &r.env
            {
                return Some(env.clone());
            }
            if let Some(env) = self.local_class_envs.get(&c) {
                return Some(env.clone());
            }
            current = self.entity(c).parent;
        }
        None
    }

    /// Where an entity's own syntax is read.
    pub fn context_of(&self, e: EntityId) -> Context {
        Context::new(e, self.env_of(e))
    }

    /// The type a type as written names.
    pub fn resolve_type(&mut self, ty: &TypeName, ctx: &Context) -> TypeId {
        match ty {
            TypeName::Builtin(words) => match Builtin::from_keywords(words) {
                Some(b) => self.intern(Type::Builtin(b)),
                None => {
                    let text: Vec<&str> = words.iter().map(|w| &**w).collect();
                    self.intern(Type::Unknown(Rc::from(text.join(" "))))
                }
            },
            TypeName::Named(name) => self.resolve_type_name(name, ctx),
            TypeName::Elaborated(key, name) => self.resolve_elaborated_type(key, name, ctx),
            TypeName::Decltype(tokens) => self.decltype_type(tokens.clone(), ctx),
            TypeName::Auto => self.intern(Type::Unknown(Rc::from("auto"))),
            TypeName::Defined(d) => match self.defined_at.get(&d.at).copied() {
                Some(e) => {
                    // Inside a specialization, the class made for it.
                    let e = self.made_for(e, ctx.scope);
                    let named = self.type_of_entity(e);
                    self.intern(Type::Elaborated {
                        qualifier: Rc::from(""),
                        named,
                    })
                }
                None => self.intern(Type::Unknown(Rc::from("<unnamed>"))),
            },
            TypeName::Qualified(q, inner) => {
                let inner = self.resolve_type(inner, ctx);
                self.qualify(inner, q.constant, q.volatile)
            }
            TypeName::Pointer(inner) => {
                let inner = self.resolve_type(inner, ctx);
                self.intern(Type::Pointer(inner))
            }
            TypeName::LvalueReference(inner) => {
                let inner = self.resolve_type(inner, ctx);
                // A reference to a reference collapses.
                let c = self.canonical(inner);
                match *self.ty(c) {
                    Type::LValueReference(_) => inner,
                    Type::RValueReference(r) => self.intern(Type::LValueReference(r)),
                    _ => self.intern(Type::LValueReference(inner)),
                }
            }
            TypeName::RvalueReference(inner) => {
                let inner = self.resolve_type(inner, ctx);
                let c = self.canonical(inner);
                match *self.ty(c) {
                    Type::LValueReference(_) | Type::RValueReference(_) => inner,
                    _ => self.intern(Type::RValueReference(inner)),
                }
            }
            TypeName::MemberPointer(class, inner) => {
                let class = self.resolve_type_name(class, ctx);
                let pointee = self.resolve_type(inner, ctx);
                self.intern(Type::MemberPointer { class, pointee })
            }
            TypeName::Array(element, size) => {
                let element = self.resolve_type(element, ctx);
                match size {
                    None => self.intern(Type::IncompleteArray(element)),
                    Some(tokens) => match self.evaluate(tokens.clone(), ctx) {
                        Ok(v) => {
                            let size = v.integer().unwrap_or(0).max(0) as u64;
                            self.intern(Type::ConstantArray { element, size })
                        }
                        Err(_) => self.intern(Type::DependentArray {
                            element,
                            size: tokens.clone(),
                        }),
                    },
                }
            }
            TypeName::Function(f) => {
                let result = self.resolve_type(&f.result, ctx);
                // A parameter of array or function type is a pointer.
                // A pack expansion (`Args...`) gives a parameter for each
                // of its elements, once known.
                let mut written: Vec<TypeId> = vec![];
                for p in &f.parameters {
                    let TypeName::Pack(inner) = &p.ty else {
                        written.push(self.resolve_type(&p.ty, ctx));
                        continue;
                    };
                    let pattern = TemplateArgument::Type((**inner).clone());
                    if self.names_unbound_pack(&pattern, ctx) {
                        written.push(self.resolve_type(inner, ctx));
                        continue;
                    }
                    let expansion = TemplateArgument::Pack(Box::new(pattern));
                    let items = self.resolve_arguments(&[expansion], ctx);
                    let flat = super::instantiate::flatten(&items);
                    if flat.iter().all(|a| matches!(a, Arg::Type(_))) {
                        written.extend(flat.iter().filter_map(|a| match a {
                            Arg::Type(t) => Some(*t),
                            _ => None,
                        }));
                    } else {
                        written.push(self.resolve_type(inner, ctx));
                    }
                }
                let parameters: Vec<TypeId> = written
                    .into_iter()
                    .map(|t| {
                        let c = self.canonical(t);
                        let u = self.unqualified(c);
                        match *self.ty(u) {
                            Type::ConstantArray { element, .. }
                            | Type::IncompleteArray(element)
                            | Type::DependentArray { element, .. } => {
                                self.intern(Type::Pointer(element))
                            }
                            Type::Function { .. } => self.intern(Type::Pointer(t)),
                            _ => t,
                        }
                    })
                    .collect();
                self.intern(Type::Function {
                    result,
                    parameters: Rc::from(parameters),
                    variadic: f.variadic,
                })
            }
            TypeName::Pack(inner) => self.resolve_type(inner, ctx),
            TypeName::Transform(name, tokens) => self.transform(name, tokens.clone(), ctx),
            TypeName::Resolved(t) => *t,
        }
    }

    /// The member a specialization made from `e`, when `scope` or one of
    /// its enclosing classes is a specialization that made one; else `e`.
    pub(crate) fn made_for(&self, e: EntityId, scope: EntityId) -> EntityId {
        let mut current = Some(scope);
        while let Some(c) = current {
            if let Some(&k) = self
                .entity(c)
                .children
                .iter()
                .find(|k| self.entity(**k).pattern == Some(e))
            {
                return k;
            }
            current = self.entity(c).parent;
        }
        e
    }

    /// The type `decltype(e)` names: worked out, dependent, or not known.
    fn decltype_type(&mut self, tokens: Tokens, ctx: &Context) -> TypeId {
        match self.decltype(tokens.clone(), ctx) {
            Ok(t) => t,
            Err(e) => {
                let text = self.token_text(tokens);
                let text = Rc::from(format!("decltype({text})"));
                match e {
                    EvalError::Dependent => self.intern(Type::Decltype(text)),
                    EvalError::Unknown => self.intern(Type::Unknown(text)),
                }
            }
        }
    }

    /// `ty` with `const` or `volatile` added.
    pub fn qualify(&mut self, ty: TypeId, constant: bool, volatile: bool) -> TypeId {
        if !constant && !volatile {
            return ty;
        }
        // A reference has no qualifiers: `const T&` with `T` a reference
        // is `T` ([dcl.ref]).
        let c = self.canonical(ty);
        if matches!(
            self.ty(c),
            Type::LValueReference(_) | Type::RValueReference(_)
        ) {
            return ty;
        }
        if let Type::Qualified {
            inner,
            constant: c,
            volatile: v,
        } = *self.ty(ty)
        {
            return self.intern(Type::Qualified {
                inner,
                constant: c || constant,
                volatile: v || volatile,
            });
        }
        self.intern(Type::Qualified {
            inner: ty,
            constant,
            volatile,
        })
    }

    /// A compiler built-in mapping types: `__remove_cvref(T)`,
    /// `_Atomic(T)` and the like.
    fn transform(&mut self, name: &str, tokens: Tokens, ctx: &Context) -> TypeId {
        let inner = Parser::type_in(&self.tokens, inner_of(&self.tokens, tokens.clone()))
            .map(|t| self.resolve_type(&t, ctx));
        let Some(inner) = inner else {
            let text = self.token_text(tokens);
            return self.intern(Type::Unknown(Rc::from(format!("{name}{text}"))));
        };
        if self.is_dependent(inner) {
            let text = self.token_text(tokens);
            return self.intern(Type::Unknown(Rc::from(format!("{name}{text}"))));
        }
        let canonical = self.canonical(inner);
        let unqualified = self.unqualified(canonical);
        match name.trim_start_matches('_').trim_end_matches("_t") {
            "Atomic" => self.intern(Type::Atomic(inner)),
            "remove_reference" | "remove_reference_t" => self.remove_reference(canonical),
            "remove_cvref" => {
                let r = self.remove_reference(canonical);
                self.unqualified(r)
            }
            "remove_cv" => unqualified,
            "remove_const" | "remove_volatile" => unqualified,
            "add_pointer" => {
                let r = self.remove_reference(canonical);
                self.intern(Type::Pointer(r))
            }
            // A reference to a reference collapses; `void` takes none.
            "add_lvalue_reference" => match *self.ty(canonical) {
                Type::LValueReference(_) => canonical,
                Type::RValueReference(r) => self.intern(Type::LValueReference(r)),
                Type::Builtin(Builtin::Void) => canonical,
                _ => self.intern(Type::LValueReference(canonical)),
            },
            "add_rvalue_reference" => match *self.ty(canonical) {
                Type::LValueReference(_) | Type::RValueReference(_) => canonical,
                Type::Builtin(Builtin::Void) => canonical,
                _ => self.intern(Type::RValueReference(canonical)),
            },
            "remove_pointer" => match *self.ty(unqualified) {
                Type::Pointer(p) => p,
                _ => canonical,
            },
            "decay" => {
                let r = self.remove_reference(canonical);
                match *self.ty(self.unqualified(r)) {
                    Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                        self.intern(Type::Pointer(element))
                    }
                    Type::Function { .. } => self.intern(Type::Pointer(r)),
                    _ => self.unqualified(r),
                }
            }
            "remove_extent" => match *self.ty(unqualified) {
                Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => element,
                _ => canonical,
            },
            "remove_all_extents" => {
                let mut t = canonical;
                while let Type::ConstantArray { element, .. } | Type::IncompleteArray(element) =
                    *self.ty(self.unqualified(t))
                {
                    t = element;
                }
                t
            }
            "underlying_type" => match *self.ty(unqualified) {
                Type::Enum(e) => self.enum_underlying(e),
                _ => canonical,
            },
            "make_signed" | "make_unsigned" => {
                let signed = name.contains("signed") && !name.contains("unsigned");
                let base = match *self.ty(unqualified) {
                    Type::Enum(e) => self.enum_underlying(e),
                    _ => unqualified,
                };
                match *self.ty(base) {
                    Type::Builtin(b) => {
                        let size = b.size_align().0;
                        let b = match (size, signed) {
                            (1, true) => Builtin::SignedChar,
                            (1, false) => Builtin::UnsignedChar,
                            (2, true) => Builtin::Short,
                            (2, false) => Builtin::UnsignedShort,
                            (4, true) => Builtin::Int,
                            (4, false) => Builtin::UnsignedInt,
                            (8, true) => Builtin::Long,
                            (8, false) => Builtin::UnsignedLong,
                            (_, true) => Builtin::Int128,
                            (_, false) => Builtin::UnsignedInt128,
                        };
                        self.intern(Type::Builtin(b))
                    }
                    _ => canonical,
                }
            }
            _ => {
                let text = self.token_text(tokens);
                self.intern(Type::Unknown(Rc::from(format!("{name}{text}"))))
            }
        }
    }

    pub(crate) fn remove_reference(&mut self, t: TypeId) -> TypeId {
        match *self.ty(t) {
            Type::LValueReference(i) | Type::RValueReference(i) => i,
            _ => t,
        }
    }

    /// A canonical type without its top `const` and `volatile`.
    pub fn unqualified(&self, t: TypeId) -> TypeId {
        match *self.ty(t) {
            Type::Qualified { inner, .. } => inner,
            _ => t,
        }
    }

    /// The type a name as written names.
    pub fn resolve_type_name(&mut self, name: &Name, ctx: &Context) -> TypeId {
        match self.resolve_name(name, ctx) {
            Some((found, qualifier)) => self.type_of_found(found, qualifier),
            None => {
                let text = self.name_text(name, ctx);
                self.intern(Type::Unknown(Rc::from(text)))
            }
        }
    }

    /// An elaborated type specifier (`struct Foo`, `class Bar`, `union Baz`):
    /// resolves an already-declared type, or when unqualified without template
    /// arguments and naming no existing type, declares an incomplete record in
    /// the nearest enclosing namespace scope (as C and C++ do for
    /// `typedef struct Foo Bar;` and `void f(struct Foo*);`).
    fn resolve_elaborated_type(&mut self, key: &str, name: &Name, ctx: &Context) -> TypeId {
        if let Some((found, qualifier)) = self.resolve_name(name, ctx) {
            let is_type = match found {
                Found::Type(_) => true,
                Found::Entity(e) => matches!(
                    self.entity(e).kind,
                    EntityKind::Record(_)
                        | EntityKind::Enumeration(_)
                        | EntityKind::Alias(_)
                        | EntityKind::TemplateParameter(_)
                ),
            };
            if is_type {
                return self.type_of_found(found, qualifier);
            }
        }
        let kind = match key {
            "class" => Some(RecordKind::Class),
            "struct" => Some(RecordKind::Struct),
            "union" => Some(RecordKind::Union),
            _ => None,
        };
        if let Some(kind) = kind
            && !name.is_qualified()
            && name.last().arguments.is_none()
            && let UnqualifiedName::Identifier(ident) = &name.last().name
        {
            // A non-type of the same name (`int stat(...)`) may hide a tag in
            // ordinary lookup; check type/namespace lookup before declaring one.
            let prev = self.block_lookup_pos;
            if self.declaring_aliases.contains(&ctx.scope) {
                self.block_lookup_pos = Some(name.last().at);
            }
            let found = self.lookup_prefix(ident, ctx.scope);
            self.block_lookup_pos = prev;
            for candidate in found {
                for g in self.follow(candidate) {
                    if matches!(
                        self.entity(g).kind,
                        EntityKind::Record(_)
                            | EntityKind::Enumeration(_)
                            | EntityKind::Alias(_)
                            | EntityKind::TemplateParameter(_)
                    ) {
                        return self.type_of_found(Found::Entity(g), Rc::from(""));
                    }
                }
            }
            let scope = self.enclosing_tag_scope(ctx.scope);
            let id = if matches!(self.entity(scope).kind, EntityKind::Block)
                && let Some(&existing) = self.block_tags.get(&(scope, ident.clone()))
            {
                existing
            } else {
                let id = EntityId(self.entities.len() as u32);
                let record = Record {
                    kind,
                    bases: Rc::from([]),
                    defined: false,
                    pack: None,
                    parameters: None,
                    written_arguments: None,
                    template: None,
                    arguments: None,
                    instance_of: None,
                    env: None,
                    instantiated: true,
                    first: id,
                    final_: false,
                    friend_declarations: vec![],
                };
                let pushed = self.push(Entity {
                    kind: EntityKind::Record(Box::new(record)),
                    name: ident.clone(),
                    parent: Some(scope),
                    at: Some(name.last().at),
                    attributes: Rc::from([]),
                    children: vec![],
                    pattern: None,
                });
                debug_assert_eq!(pushed, id);
                if matches!(self.entity(scope).kind, EntityKind::Block) {
                    self.block_tags.insert((scope, ident.clone()), id);
                }
                id
            };
            let table = self.scopes.entry(scope).or_default();
            if !table
                .names
                .get(ident.as_ref())
                .is_some_and(|ids| ids.contains(&id))
            {
                table.add(ident, id);
            }
            let named = self.intern(Type::Record(id));
            return self.intern(Type::Elaborated {
                qualifier: Rc::from(""),
                named,
            });
        }
        let text = self.name_text(name, ctx);
        self.intern(Type::Unknown(Rc::from(text)))
    }

    /// Registers any unqualified elaborated record tags (`struct Tag`,
    /// `class Tag`, `union Tag`) appearing inside `ty` in the current scope
    /// without eagerly resolving unrelated sub-types. Used at block-local
    /// alias declarations (`using A = struct Tag*;`, `typedef struct Tag* A;`)
    /// so tag lookup visibility stays tied to the declaration on every pass.
    pub(crate) fn register_elaborated_tags(&mut self, ty: &TypeName, ctx: &Context) {
        match ty {
            TypeName::Elaborated(key, name) => {
                for part in &name.parts {
                    if let Some(args) = &part.arguments {
                        for arg in args {
                            self.register_elaborated_tags_in_arg(arg, ctx);
                        }
                    }
                }
                if matches!(key.as_ref(), "class" | "struct" | "union") {
                    let _ = self.resolve_elaborated_type(key, name, ctx);
                }
            }
            TypeName::Qualified(_, i)
            | TypeName::Pointer(i)
            | TypeName::LvalueReference(i)
            | TypeName::RvalueReference(i)
            | TypeName::MemberPointer(_, i)
            | TypeName::Array(i, _)
            | TypeName::Pack(i) => self.register_elaborated_tags(i, ctx),
            TypeName::Function(ft) => {
                self.register_elaborated_tags(&ft.result, ctx);
                for p in &ft.parameters {
                    self.register_elaborated_tags(&p.ty, ctx);
                }
            }
            TypeName::Named(name) => {
                for part in &name.parts {
                    if let Some(args) = &part.arguments {
                        for arg in args {
                            self.register_elaborated_tags_in_arg(arg, ctx);
                        }
                    }
                }
            }
            TypeName::Decltype(tokens) => self.register_elaborated_tags_in_tokens(tokens, ctx),
            _ => {}
        }
    }

    fn register_elaborated_tags_in_arg(&mut self, arg: &TemplateArgument, ctx: &Context) {
        match arg {
            TemplateArgument::Type(t) => self.register_elaborated_tags(t, ctx),
            TemplateArgument::Pack(inner) => self.register_elaborated_tags_in_arg(inner, ctx),
            TemplateArgument::Expression(tokens) => {
                self.register_elaborated_tags_in_tokens(tokens, ctx);
            }
        }
    }

    /// Scans an unevaluated expression token range (such as a `decltype(...)`
    /// operand) for unqualified elaborated record tags (`struct Tag`,
    /// `class Tag`, `union Tag`) that are declared in the enclosing scope,
    /// skipping lambda bodies (whose tags belong to the lambda's own block).
    fn register_elaborated_tags_in_tokens(&mut self, tokens: &Tokens, ctx: &Context) {
        let mut new_array_brackets = Vec::new();
        let mut i = tokens.start;
        while i < tokens.end {
            if self.tokens[i].text.as_ref() == "new"
                && (i == tokens.start || self.tokens[i - 1].text.as_ref() != "operator")
                && let Some(bracket) = self.new_array_bracket_at(i, tokens.end)
            {
                new_array_brackets.push(bracket);
            }
            // Recognize lambda expressions via the parser: only init-captures
            // (`[...]`) are in the enclosing block scope; template parameters,
            // parameters, trailing return type, and body belong to the closure
            // class / lambda scope and do not introduce tags into the enclosing
            // block. Using the parser also avoids mistaking `a[0] < ...` for a
            // lambda template parameter list.
            if self.tokens[i].text.as_ref() == "["
                && !new_array_brackets.contains(&i)
                && self.lambda_starts_at(i, tokens.start)
                && let Some(lambda) = crate::Parser::lambda_in(&self.tokens, i, tokens.end)
                && self.is_valid_lambda_captures(&lambda.captures)
            {
                if !lambda.captures.is_empty() {
                    self.register_elaborated_tags_in_tokens(&lambda.captures, ctx);
                }
                i = lambda.body.end;
                continue;
            }
            let key = self.tokens[i].text.clone();
            let preceded_by_enum = i > tokens.start && self.tokens[i - 1].text.as_ref() == "enum";
            if matches!(key.as_ref(), "struct" | "class" | "union")
                && !preceded_by_enum
                && i + 1 < tokens.end
                && self.tokens[i + 1].kind == TokenKind::Identifier
                && !crate::is_keyword(&self.tokens[i + 1].text)
            {
                let next = self.tokens.get(i + 2).map(|t| t.text.as_ref());
                if !matches!(next, Some("::" | "<")) {
                    let name = Name {
                        global: false,
                        parts: vec![crate::syntax::NamePart {
                            name: UnqualifiedName::Identifier(self.tokens[i + 1].text.clone()),
                            arguments: None,
                            template_keyword: false,
                            at: i + 1,
                        }],
                    };
                    let _ = self.resolve_elaborated_type(&key, &name, ctx);
                }
                i += 2;
                continue;
            }
            i += 1;
        }
    }

    /// Whether `[` at `i` within an expression starting at `start` is in a
    /// lambda-expression position (as opposed to subscripting `a[0]` or `[[`).
    fn lambda_starts_at(&self, i: usize, start: usize) -> bool {
        if self
            .tokens
            .get(i + 1)
            .is_some_and(|t| t.text.as_ref() == "[")
        {
            return false;
        }
        if i <= start {
            return true;
        }
        let prev = &self.tokens[i - 1];
        match prev.kind {
            TokenKind::Identifier => matches!(
                &*prev.text,
                "return"
                    | "co_return"
                    | "co_yield"
                    | "co_await"
                    | "throw"
                    | "sizeof"
                    | "delete"
                    | "__extension__"
                    | "else"
                    | "case"
                    | "and"
                    | "or"
                    | "not"
                    | "bitand"
                    | "bitor"
                    | "xor"
                    | "compl"
                    | "and_eq"
                    | "or_eq"
                    | "xor_eq"
                    | "not_eq"
            ),
            TokenKind::Number | TokenKind::Character | TokenKind::String => false,
            _ => !matches!(&*prev.text, ")" | "]" | "}"),
        }
    }

    /// Parses the `new-type-id` of a `new`-expression starting at `new_pos`
    /// and returns the index of its opening array-bound `[` (if any), so that
    /// `new int[1]{...}`, `new int*[n]{...}`, and `new Box<int>[n]{...}` are
    /// not mistaken for lambda expressions without confusing infix comparisons
    /// such as `new Box<int> < ptr > [] { ... }()`.
    fn new_array_bracket_at(&self, new_pos: usize, end: usize) -> Option<usize> {
        let mut p = new_pos + 1;
        // Skip optional placement arguments: `new (buf) T[n]{...}`.
        if p < end && self.tokens[p].text.as_ref() == "(" {
            p = self.skip_balanced_group(p, end, "(", ")")?;
        }
        let mut saw_type = false;
        let mut saw_named = false;
        while p < end {
            let text = self.tokens[p].text.as_ref();
            if matches!(text, "const" | "volatile") {
                saw_type = true;
                p += 1;
                continue;
            }
            if !saw_named
                && matches!(
                    text,
                    "unsigned"
                        | "signed"
                        | "short"
                        | "long"
                        | "int"
                        | "char"
                        | "wchar_t"
                        | "char8_t"
                        | "char16_t"
                        | "char32_t"
                        | "bool"
                        | "float"
                        | "double"
                        | "void"
                        | "auto"
                        | "struct"
                        | "class"
                        | "union"
                        | "enum"
                        | "typename"
                        | "__int128"
                )
            {
                saw_type = true;
                p += 1;
                continue;
            }
            if !saw_named && matches!(text, "decltype" | "typeof" | "__typeof" | "__typeof__") {
                p += 1;
                if p >= end || self.tokens[p].text.as_ref() != "(" {
                    return None;
                }
                p = self.skip_balanced_group(p, end, "(", ")")?;
                saw_type = true;
                saw_named = true;
                continue;
            }
            if !saw_named
                && (text == "::"
                    || (self.tokens[p].kind == TokenKind::Identifier && !crate::is_keyword(text)))
            {
                if text == "::" {
                    p += 1;
                }
                loop {
                    if p >= end
                        || self.tokens[p].kind != TokenKind::Identifier
                        || crate::is_keyword(&self.tokens[p].text)
                    {
                        return None;
                    }
                    p += 1;
                    if p < end && self.tokens[p].text.as_ref() == "<" {
                        p = self.skip_balanced_angles(p, end)?;
                    }
                    if p < end && self.tokens[p].text.as_ref() == "::" {
                        p += 1;
                        if p < end && self.tokens[p].text.as_ref() == "template" {
                            p += 1;
                        }
                        continue;
                    }
                    break;
                }
                saw_type = true;
                saw_named = true;
                continue;
            }
            break;
        }
        if !saw_type {
            return None;
        }
        while p < end
            && matches!(
                self.tokens[p].text.as_ref(),
                "*" | "const" | "volatile" | "restrict" | "__restrict" | "__restrict__"
            )
        {
            p += 1;
        }
        (p < end && self.tokens[p].text.as_ref() == "[").then_some(p)
    }

    fn skip_balanced_group(
        &self,
        start: usize,
        end: usize,
        open: &str,
        close: &str,
    ) -> Option<usize> {
        let mut depth = 0usize;
        for (k, tok) in self.tokens.iter().enumerate().take(end).skip(start) {
            let t = tok.text.as_ref();
            if t == open {
                depth += 1;
            } else if t == close {
                depth -= 1;
                if depth == 0 {
                    return Some(k + 1);
                }
            }
        }
        None
    }

    fn skip_balanced_angles(&self, start: usize, end: usize) -> Option<usize> {
        let mut angle_depth = 1usize;
        let mut paren_depth = 0usize;
        let mut k = start + 1;
        while k < end && angle_depth > 0 {
            match self.tokens[k].text.as_ref() {
                "(" | "[" | "{" => paren_depth += 1,
                ")" | "]" | "}" => {
                    if paren_depth == 0 {
                        return None;
                    }
                    paren_depth -= 1;
                }
                "<" if paren_depth == 0 => angle_depth += 1,
                ">" if paren_depth == 0 => angle_depth -= 1,
                ">>" if paren_depth == 0 => {
                    angle_depth = angle_depth.saturating_sub(2);
                }
                ";" | "=" if paren_depth == 0 => return None,
                _ => {}
            }
            k += 1;
        }
        (angle_depth == 0 && paren_depth == 0).then_some(k)
    }

    /// Whether `captures` (the inner token range of `[...]`) has valid C++
    /// lambda capture-list syntax, rejecting array bounds such as `[1]` or
    /// `[n + 1]` in `new`-expressions.
    fn is_valid_lambda_captures(&self, captures: &Tokens) -> bool {
        if captures.is_empty() {
            return true;
        }
        let mut item_start = captures.start;
        let mut first = true;
        let mut depth = 0usize;
        let mut i = captures.start;
        while i <= captures.end {
            let at_sep = i == captures.end || (depth == 0 && self.tokens[i].text.as_ref() == ",");
            if at_sep {
                if !self.is_valid_lambda_capture_item(item_start..i, first) {
                    return false;
                }
                first = false;
                item_start = i + 1;
                i += 1;
                continue;
            }
            match self.tokens[i].text.as_ref() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                "<" if depth == 0 && i > captures.start => {
                    if let Some(after) = self.skip_capture_template_args(i, captures.end) {
                        i = after;
                        continue;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        true
    }

    /// Skips a balanced `<...>` template argument list inside a lambda
    /// init-capture (such as `p = value<int, char>` or `p = Foo<int, char>(0)`)
    /// so its inner commas do not split the capture list.
    fn skip_capture_template_args(&self, start: usize, end: usize) -> Option<usize> {
        if self.tokens[start - 1].kind != TokenKind::Identifier {
            return None;
        }
        let k = self.skip_balanced_angles(start, end)?;
        if k == end {
            return Some(k);
        }
        let after = self.tokens[k].text.as_ref();
        matches!(
            after,
            "," | "("
                | "{"
                | "::"
                | "."
                | "->"
                | ")"
                | "]"
                | "}"
                | "+"
                | "-"
                | "*"
                | "/"
                | "%"
                | "&"
                | "|"
                | "^"
                | "&&"
                | "||"
                | "=="
                | "!="
                | "<"
                | "<="
                | ">="
                | "<=>"
                | "?"
                | ":"
                | "<<"
                | ">>"
                | "and"
                | "or"
                | "bitand"
                | "bitor"
                | "xor"
                | "not_eq"
        )
        .then_some(k)
    }

    fn is_valid_lambda_capture_item(&self, item: Tokens, first: bool) -> bool {
        if item.is_empty() {
            return false;
        }
        if first
            && item.len() == 1
            && matches!(self.tokens[item.start].text.as_ref(), "=" | "&" | "bitand")
        {
            return true;
        }
        if item.len() == 1 && self.tokens[item.start].text.as_ref() == "this" {
            return true;
        }
        if item.len() == 2
            && self.tokens[item.start].text.as_ref() == "*"
            && self.tokens[item.start + 1].text.as_ref() == "this"
        {
            return true;
        }
        let mut cur = item.start;
        if matches!(self.tokens[cur].text.as_ref(), "&" | "bitand") {
            cur += 1;
        }
        let had_leading_pack = cur < item.end && self.tokens[cur].text.as_ref() == "...";
        if had_leading_pack {
            cur += 1;
        }
        if cur >= item.end
            || self.tokens[cur].kind != TokenKind::Identifier
            || crate::is_keyword(&self.tokens[cur].text)
        {
            return false;
        }
        cur += 1;
        if cur == item.end {
            return !had_leading_pack;
        }
        match self.tokens[cur].text.as_ref() {
            "..." => !had_leading_pack && cur + 1 == item.end,
            "=" => cur + 1 < item.end,
            "(" | "{" => {
                let open = self.tokens[cur].text.as_ref();
                let close = if open == "(" { ")" } else { "}" };
                self.skip_balanced_group(cur, item.end, open, close) == Some(item.end)
            }
            _ => false,
        }
    }

    /// The nearest enclosing block scope, namespace's first declaration, or
    /// the unit — where an elaborated-type-specifier declares an unseen tag
    /// ([dcl.type.elab]/3).
    fn enclosing_tag_scope(&self, from: EntityId) -> EntityId {
        let mut current = Some(from);
        while let Some(e) = current {
            match self.entity(e).kind {
                EntityKind::Block => return e,
                EntityKind::Namespace { first, .. } => return first,
                EntityKind::Unit => return EntityId::UNIT,
                _ => current = self.entity(e).parent,
            }
        }
        EntityId::UNIT
    }

    /// The type found for a name, with the qualifier it was written with.
    pub(crate) fn type_of_found(&mut self, found: Found, qualifier: Rc<str>) -> TypeId {
        let named = match found {
            Found::Type(t) => t,
            Found::Entity(e) => self.type_of_entity(e),
        };
        match self.ty(named) {
            Type::Parameter(_) | Type::Substituted { .. } | Type::DependentName { .. }
                if qualifier.is_empty() =>
            {
                named
            }
            Type::Unknown(_) => named,
            _ => self.intern(Type::Elaborated { qualifier, named }),
        }
    }

    /// The type an entity that is a type names.
    pub fn type_of_entity(&mut self, e: EntityId) -> TypeId {
        match &self.entity(e).kind {
            EntityKind::Record(r) => {
                let first = r.first;
                self.intern(Type::Record(first))
            }
            EntityKind::Enumeration(_) => {
                let first = self.first_enum(e);
                self.intern(Type::Enum(first))
            }
            EntityKind::Alias(_) => match self.alias_type(e) {
                Some(underlying) => self.intern(Type::Typedef {
                    declaration: e,
                    underlying,
                }),
                None => self.intern(Type::Unknown(self.entity(e).name.clone())),
            },
            EntityKind::TemplateParameter(_) => self.intern(Type::Parameter(e)),
            _ => {
                let name = self.entity(e).name.clone();
                self.intern(Type::Unknown(name))
            }
        }
    }

    /// The type a (non-template) alias stands for.
    pub fn alias_type(&mut self, alias: EntityId) -> Option<TypeId> {
        let EntityKind::Alias(a) = &self.entity(alias).kind else {
            return None;
        };
        let ty = a.ty.clone();
        let ctx = self.context_of(alias);
        self.declaring_aliases.push(alias);
        let resolved = self.resolve_type(&ty, &ctx);
        self.declaring_aliases.pop();
        Some(self.vector_of(alias, resolved, &ctx))
    }

    /// `typedef T V __attribute__((vector_size(N)))`: a vector of `T`s,
    /// `N` bytes in all.
    fn vector_of(&mut self, alias: EntityId, element: TypeId, ctx: &Context) -> TypeId {
        let attributes = self.entity(alias).attributes.clone();
        for a in attributes.iter() {
            if &*a.name != "vector_size" && &*a.name != "__vector_size__" {
                continue;
            }
            let Some(tokens) = &a.arguments else { continue };
            if let Ok(v) = self.evaluate(tokens.clone(), ctx)
                && let Some(bytes) = v.integer().filter(|b| *b > 0)
            {
                let element = self.canonical(element);
                return self.intern(Type::Vector {
                    element,
                    bytes: bytes as u64,
                });
            }
        }
        element
    }

    /// What a name as written means where `ctx` is, and the qualifier it
    /// was written with (`std::`), as written.
    pub fn resolve_name(&mut self, name: &Name, ctx: &Context) -> Option<(Found, Rc<str>)> {
        let mut scope: Option<Found> = name.global.then_some(Found::Entity(EntityId::UNIT));
        let mut qualifier = String::new();
        if name.global {
            qualifier.push_str("::");
        }
        let count = name.parts.len();
        let mut result = None;
        for (i, part) in name.parts.iter().enumerate() {
            let last = i + 1 == count;
            let found = self.resolve_part(part, scope, !last, ctx)?;
            if !last {
                let text = self.part_text(part, ctx);
                qualifier.push_str(&text);
                qualifier.push_str("::");
            }
            scope = Some(found);
            result = Some(found);
        }
        result.map(|f| (f, Rc::from(qualifier)))
    }

    /// What a qualified name's qualifier (every part but the last) names,
    /// each part read as [`resolve_name`](Self::resolve_name) reads it
    /// before a `::`: only namespaces, types and templates count.
    pub(crate) fn resolve_qualifier(&mut self, name: &Name, ctx: &Context) -> Option<Found> {
        let mut scope: Option<Found> = name.global.then_some(Found::Entity(EntityId::UNIT));
        for part in &name.parts[..name.parts.len().saturating_sub(1)] {
            scope = Some(self.resolve_part(part, scope, true, ctx)?);
        }
        scope
    }

    /// One part of a name, in `scope` or where `ctx` is; `prefix` when a
    /// `::` follows it.
    fn resolve_part(
        &mut self,
        part: &NamePart,
        scope: Option<Found>,
        prefix: bool,
        ctx: &Context,
    ) -> Option<Found> {
        let identifier: Rc<str> = match &part.name {
            UnqualifiedName::Identifier(i) => i.clone(),
            UnqualifiedName::Operator(o) if !prefix => Rc::from(o.function_name()),
            UnqualifiedName::Decltype(tokens) => {
                return Some(Found::Type(self.decltype_type(tokens.clone(), ctx)));
            }
            _ => return None,
        };
        if scope.is_none()
            && let Some(t) = self.builtin_template(&identifier, part, ctx)
        {
            return Some(Found::Type(t));
        }
        let candidates = match scope {
            // Before `::` only namespaces, types and templates count.
            None => {
                let prev = self.block_lookup_pos;
                if self.declaring_aliases.contains(&ctx.scope) {
                    self.block_lookup_pos = Some(part.at);
                }
                let found = if prefix {
                    self.lookup_prefix(&identifier, ctx.scope)
                } else {
                    self.lookup(&identifier, ctx.scope)
                };
                self.block_lookup_pos = prev;
                found
            }
            Some(Found::Entity(s)) => self.lookup_in(s, &identifier),
            Some(Found::Type(t)) => {
                if self.is_dependent(t) {
                    let arguments = part
                        .arguments
                        .as_ref()
                        .map(|a| Rc::from(self.resolve_arguments(a, ctx)));
                    return Some(Found::Type(self.intern(Type::DependentName {
                        qualifier: t,
                        name: identifier,
                        arguments,
                    })));
                }
                match self.record_of(t) {
                    Some(r) => {
                        let def = self.definition(r).unwrap_or(r);
                        self.lookup_in(def, &identifier)
                    }
                    None => {
                        let c = self.canonical(t);
                        match self.ty(c).clone() {
                            Type::Enum(e) => self.lookup_in(e, &identifier),
                            _ => vec![],
                        }
                    }
                }
            }
        };
        let mut followed = vec![];
        for c in candidates {
            followed.extend(self.follow(c));
        }
        let pick = if part.arguments.is_some() {
            followed
                .iter()
                .copied()
                .find(|c| self.is_template_entity(*c))
                .or_else(|| followed.first().copied())
        } else {
            followed
                .iter()
                .copied()
                .find(|c| {
                    !matches!(
                        &self.entity(*c).kind,
                        EntityKind::Function(_) | EntityKind::Using(_)
                    )
                })
                .or_else(|| followed.first().copied())
        }?;
        self.meaning(pick, part, ctx)
    }

    /// Whether an entity is a template a name can give arguments to.
    pub(crate) fn is_template_entity(&self, e: EntityId) -> bool {
        match &self.entity(e).kind {
            EntityKind::Record(r) => r.parameters.is_some() && r.written_arguments.is_none(),
            EntityKind::Alias(a) => a.parameters.is_some(),
            EntityKind::Variable(v) => v.parameters.is_some(),
            EntityKind::Function(f) => f.parameters.is_some(),
            EntityKind::TemplateParameter(p) => p.kind == ParameterKind::Template,
            EntityKind::Concept => true,
            _ => false,
        }
    }

    /// What an entity found for a part of a name means, with the part's
    /// template arguments applied.
    fn meaning(&mut self, e: EntityId, part: &NamePart, ctx: &Context) -> Option<Found> {
        // A specialization's own name given arguments names its template.
        if part.arguments.is_some()
            && let Some(t) = self.record(e).and_then(|r| r.template)
        {
            return self.meaning(t, part, ctx);
        }
        let kind = self.entity(e).kind.clone();
        match kind {
            EntityKind::TemplateParameter(p) => {
                let bound = ctx.env.as_ref().and_then(|env| env.get(e).cloned());
                match (bound, p.kind) {
                    (Some(Arg::Type(t)), _) => Some(Found::Type(self.intern(Type::Substituted {
                        parameter: e,
                        replacement: t,
                    }))),
                    (Some(Arg::Template(t)), _) => match &part.arguments {
                        Some(_) => self.meaning(t, part, ctx),
                        None => Some(Found::Entity(t)),
                    },
                    (_, ParameterKind::Type) => Some(Found::Type(self.intern(Type::Parameter(e)))),
                    (_, ParameterKind::Template) if part.arguments.is_some() => {
                        let args = self.resolve_arguments(part.arguments.as_ref()?, ctx);
                        Some(Found::Type(self.intern(Type::Specialization {
                            template: e,
                            arguments: Rc::from(args),
                            aliased: None,
                        })))
                    }
                    _ => Some(Found::Entity(e)),
                }
            }
            EntityKind::Record(r) if r.parameters.is_some() && r.written_arguments.is_none() => {
                let template = r.first;
                match &part.arguments {
                    Some(written) => {
                        let args = self.resolve_arguments(written, ctx);
                        Some(Found::Type(self.specialization_type(template, args, ctx)))
                    }
                    None => Some(self.injected(template, ctx)),
                }
            }
            EntityKind::Alias(a) if a.parameters.is_some() => match &part.arguments {
                Some(written) => {
                    let args = self.resolve_arguments(written, ctx);
                    Some(Found::Type(self.alias_specialization(e, args, ctx)))
                }
                None => Some(Found::Entity(e)),
            },
            // An alias a function body declares names its type, read where
            // it is declared, with the function's template arguments where
            // it is used.
            EntityKind::Alias(a) if self.is_local_alias(e) => {
                let ty = a.ty.clone();
                let local = Context::new(e, ctx.env.clone());
                self.declaring_aliases.push(e);
                let resolved = self.resolve_type(&ty, &local);
                self.declaring_aliases.pop();
                Some(Found::Type(resolved))
            }
            EntityKind::Alias(_) => {
                let t = self.type_of_entity(e);
                Some(Found::Type(t))
            }
            _ => Some(Found::Entity(e)),
        }
    }

    /// A class template's name without arguments: inside the template, the
    /// specialization being defined.
    fn injected(&mut self, template: EntityId, ctx: &Context) -> Found {
        let mut current = Some(ctx.scope);
        while let Some(c) = current {
            if let Some(r) = self.record(c) {
                if r.template == Some(template) && r.instance_of.is_some() {
                    return Found::Entity(c);
                }
                if r.first == template && r.parameters.is_some() {
                    let params = r.parameters.clone().unwrap_or_default();
                    let args: Vec<Arg> = params
                        .iter()
                        .map(|p| self.parameter_argument(*p, ctx))
                        .collect();
                    return Found::Type(self.specialization_type(template, args, ctx));
                }
            }
            current = self.entity(c).parent;
        }
        Found::Entity(template)
    }

    /// A template parameter as an argument: its value where it has one.
    fn parameter_argument(&mut self, p: EntityId, ctx: &Context) -> Arg {
        if let Some(a) = ctx.env.as_ref().and_then(|env| env.get(p).cloned()) {
            return a;
        }
        match &self.entity(p).kind {
            EntityKind::TemplateParameter(tp) if tp.kind == ParameterKind::Type => {
                Arg::Type(self.intern(Type::Parameter(p)))
            }
            EntityKind::TemplateParameter(tp) if tp.kind == ParameterKind::Template => {
                Arg::Template(p)
            }
            _ => {
                let at = self.entity(p).at.unwrap_or(0);
                Arg::Dependent(at..at, p)
            }
        }
    }

    /// `X<args>` for a class template: the specialization's type as
    /// written, naming the specialization once the arguments are known.
    pub fn specialization_type(
        &mut self,
        template: EntityId,
        args: Vec<Arg>,
        ctx: &Context,
    ) -> TypeId {
        let dependent = args.iter().any(|a| self.arg_is_dependent(a));
        let aliased = if dependent {
            None
        } else {
            let canonical = self.complete_arguments(template, &args, ctx);
            canonical.map(|c| {
                let s = self.specialize(template, c);
                self.intern(Type::Record(s))
            })
        };
        self.intern(Type::Specialization {
            template,
            arguments: Rc::from(args),
            aliased,
        })
    }

    /// `A<args>` for an alias template: the type it stands for with its
    /// parameters given the arguments.
    fn alias_specialization(&mut self, alias: EntityId, args: Vec<Arg>, ctx: &Context) -> TypeId {
        let params = self
            .parameters_of(alias)
            .map(|p| p.to_vec())
            .unwrap_or_default();
        let mut env = self.env_of(alias).map(|e| (*e).clone()).unwrap_or_default();
        if let Some(outer) = &ctx.env {
            for (k, v) in &outer.bindings {
                env.bindings.entry(*k).or_insert_with(|| v.clone());
            }
        }
        self.bind(&params, &args, &mut env);
        // Parameters left out take their defaults, read with the ones
        // before them bound: once the arguments are known, and not while
        // this alias's defaults are being read already.
        let known = !args.iter().any(|a| self.arg_is_dependent(a));
        let defaulting = known && !self.defaulting.contains(&alias);
        if defaulting {
            self.defaulting.push(alias);
        }
        for p in &params {
            if !defaulting || env.bindings.contains_key(p) {
                continue;
            }
            let EntityKind::TemplateParameter(tp) = self.entity(*p).kind.clone() else {
                continue;
            };
            let dctx = Context::new(alias, Some(Rc::new(env.clone())));
            let value = if let Some(t) = &tp.default_type {
                Arg::Type(self.resolve_type(t, &dctx))
            } else if let Some(v) = &tp.default_value {
                match self.evaluate(v.clone(), &dctx) {
                    Ok(v) => Arg::Value(v),
                    Err(_) => continue,
                }
            } else {
                continue;
            };
            env.bindings.insert(*p, value);
        }
        if defaulting {
            self.defaulting.pop();
        }
        // A value is of its parameter's type: `A<long, 1>` gives an
        // `unsigned long N` the value 1ul, which `std::min(N, 0ul)` takes.
        for p in &params {
            let EntityKind::TemplateParameter(tp) = self.entity(*p).kind.clone() else {
                continue;
            };
            let (
                Some(ty),
                Some(Arg::Value(Value::Integer(v, _)) | Arg::Written(Value::Integer(v, _), _)),
            ) = (tp.ty.clone(), env.bindings.get(p).cloned())
            else {
                continue;
            };
            let pctx = Context::new(alias, Some(Rc::new(env.clone())));
            let t = self.resolve_type(&ty, &pctx);
            if self.is_dependent(t) || matches!(self.ty(t), Type::Unknown(_)) {
                continue;
            }
            let t = self.canonical(t);
            let t = self.unqualified(t);
            if !matches!(self.ty(t), Type::Builtin(_) | Type::Enum(_)) {
                continue;
            }
            let v = super::instantiate::convert_value(self, v, t);
            env.bindings.insert(*p, Arg::Value(Value::Integer(v, t)));
        }
        let EntityKind::Alias(a) = &self.entity(alias).kind else {
            unreachable!("an alias template")
        };
        let ty = a.ty.clone();
        let inner = Context::new(alias, Some(Rc::new(env)));
        let aliased = self.resolve_type(&ty, &inner);
        self.intern(Type::Specialization {
            template: alias,
            arguments: Rc::from(args),
            aliased: Some(aliased),
        })
    }

    /// Binds a template's parameters to arguments, a pack parameter taking
    /// all the rest.
    pub(crate) fn bind(&mut self, params: &[EntityId], args: &[Arg], env: &mut Env) {
        let mut i = 0;
        for p in params {
            let pack = matches!(&self.entity(*p).kind,
                EntityKind::TemplateParameter(tp) if tp.pack);
            if pack {
                let rest: Vec<Arg> = args.get(i..).unwrap_or(&[]).to_vec();
                // A pack passed on whole is already a pack.
                let value = match rest.as_slice() {
                    [Arg::Pack(_)] => rest[0].clone(),
                    _ => Arg::Pack(Rc::from(rest)),
                };
                env.bindings.insert(*p, value);
                i = args.len();
            } else if let Some(a) = args.get(i) {
                env.bindings.insert(*p, a.clone());
                i += 1;
            }
        }
    }

    /// Template arguments as written, read where `ctx` is; packs that are
    /// expanded are spliced in.
    pub fn resolve_arguments(&mut self, written: &[TemplateArgument], ctx: &Context) -> Vec<Arg> {
        let mut out = vec![];
        for w in written {
            // `Ts...` may be read as a type that is a pack expansion.
            let expanded;
            let w = match w {
                TemplateArgument::Expression(t)
                    if t.len() > 1 && self.tokens[t.end - 1].is("...") =>
                {
                    expanded = TemplateArgument::Pack(Box::new(TemplateArgument::Expression(
                        t.start..t.end - 1,
                    )));
                    &expanded
                }
                TemplateArgument::Type(TypeName::Pack(inner)) => {
                    expanded =
                        TemplateArgument::Pack(Box::new(TemplateArgument::Type((**inner).clone())));
                    &expanded
                }
                w => w,
            };
            // `__builtin_dedup_pack<Ts...>...`: the types, each once.
            if let TemplateArgument::Pack(inner) = w
                && let TemplateArgument::Type(TypeName::Named(n)) = &**inner
                && n.parts.len() == 1
                && !n.global
                && matches!(&n.parts[0].name,
                    UnqualifiedName::Identifier(i) if &**i == "__builtin_dedup_pack")
                && let Some(args) = &n.parts[0].arguments
            {
                let items = self.resolve_arguments(args, ctx);
                if items.iter().any(|a| self.arg_is_dependent(a)) {
                    out.push(Arg::Pack(Rc::from(items)));
                    continue;
                }
                let mut seen: Vec<Arg> = vec![];
                for a in items {
                    let c = self.canonical_arg(&a);
                    if !seen.iter().any(|s| self.same_arg(s, &c)) {
                        seen.push(c);
                        out.push(a);
                    }
                }
                continue;
            }
            match w {
                TemplateArgument::Pack(inner) => {
                    let packs = self.packs_in_argument(inner, ctx);
                    match packs.first() {
                        Some((_, len)) => {
                            let len = *len;
                            for k in 0..len {
                                let mut env =
                                    ctx.env.as_ref().map(|e| (**e).clone()).unwrap_or_default();
                                for (p, _) in &packs {
                                    if let Some(Arg::Pack(items)) =
                                        ctx.env.as_ref().and_then(|e| e.get(*p)).cloned()
                                        && let Some(item) = items.get(k)
                                    {
                                        env.bindings.insert(*p, item.clone());
                                    }
                                }
                                let inner_ctx = Context::new(ctx.scope, Some(Rc::new(env)));
                                out.push(self.resolve_argument(inner, &inner_ctx));
                            }
                        }
                        None => {
                            let a = self.resolve_argument(inner, ctx);
                            match a {
                                Arg::Pack(items) => out.extend(items.iter().cloned()),
                                // An expansion of packs not known yet stays
                                // one, a pattern for deduction.
                                a if self.names_unbound_pack(inner, ctx) => {
                                    out.push(Arg::Pack(Rc::from([a])))
                                }
                                a => out.push(a),
                            }
                        }
                    }
                }
                w => out.push(self.resolve_argument(w, ctx)),
            }
        }
        out
    }

    /// The pack parameters with values that a pack expansion's pattern
    /// names, with their lengths.
    pub(crate) fn packs_in_argument(
        &mut self,
        arg: &TemplateArgument,
        ctx: &Context,
    ) -> Vec<(EntityId, usize)> {
        let Some(env) = ctx.env.clone() else {
            return vec![];
        };
        let tokens: Vec<Rc<str>> = match arg {
            TemplateArgument::Expression(t) => {
                let mut names = vec![];
                expression_identifiers(&self.tokens[t.clone()], &mut names);
                names
            }
            TemplateArgument::Type(t) => {
                let mut names = vec![];
                type_identifiers(&self.tokens, t, &mut names);
                names
            }
            TemplateArgument::Pack(inner) => return self.packs_in_argument(inner, ctx),
        };
        let mut out = vec![];
        for name in tokens {
            for e in self.lookup(&name, ctx.scope) {
                if let Some(Arg::Pack(items)) = env.get(e)
                    && !out.iter().any(|(p, _)| *p == e)
                {
                    out.push((e, items.len()));
                }
            }
        }
        out
    }

    /// A compiler's built-in template: `__type_pack_element<I, Ts...>` and
    /// `__make_integer_seq<S, T, N>`.
    fn builtin_template(&mut self, name: &str, part: &NamePart, ctx: &Context) -> Option<TypeId> {
        if !matches!(name, "__type_pack_element" | "__make_integer_seq") {
            return None;
        }
        let written = part.arguments.as_ref()?;
        let args = self.resolve_arguments(written, ctx);
        if args.iter().any(|a| self.arg_is_dependent(a)) {
            return Some(self.intern(Type::Unknown(Rc::from(format!("{name}<...>")))));
        }
        match name {
            "__type_pack_element" => {
                let index = match args.first()? {
                    Arg::Value(v) | Arg::Written(v, _) => v.integer()? as usize,
                    _ => return None,
                };
                match args.get(index + 1)? {
                    Arg::Type(t) => Some(*t),
                    _ => None,
                }
            }
            _ => {
                let (Arg::Template(seq), Arg::Type(t), Arg::Value(n) | Arg::Written(n, _)) = (
                    args.first()?.clone(),
                    args.get(1)?.clone(),
                    args.get(2)?.clone(),
                ) else {
                    return None;
                };
                let n = n.integer()?.max(0);
                let mut items = vec![Arg::Type(t)];
                for k in 0..n {
                    items.push(Arg::Value(Value::Integer(k, t)));
                }
                let ctx = Context::new(seq, None);
                Some(self.specialization_type(seq, items, &ctx))
            }
        }
    }

    /// Whether an argument names a template parameter pack with no value
    /// where `ctx` is.
    fn names_unbound_pack(&mut self, arg: &TemplateArgument, ctx: &Context) -> bool {
        let names: Vec<Rc<str>> = match arg {
            TemplateArgument::Expression(t) => self.tokens[t.clone()]
                .iter()
                .filter(|t| t.kind == TokenKind::Identifier)
                .map(|t| t.text.clone())
                .collect(),
            TemplateArgument::Type(t) => {
                let mut names = vec![];
                type_identifiers(&self.tokens, t, &mut names);
                names
            }
            TemplateArgument::Pack(inner) => return self.names_unbound_pack(inner, ctx),
        };
        for name in names {
            for e in self.lookup(&name, ctx.scope) {
                if matches!(&self.entity(e).kind, EntityKind::TemplateParameter(tp) if tp.pack)
                    && ctx.env.as_ref().and_then(|env| env.get(e)).is_none()
                {
                    return true;
                }
            }
        }
        false
    }

    /// One template argument as written.
    pub fn resolve_argument(&mut self, written: &TemplateArgument, ctx: &Context) -> Arg {
        match written {
            TemplateArgument::Type(TypeName::Named(name)) => {
                match self.resolve_name(name, ctx) {
                    Some((Found::Entity(e), q)) => self.argument_of_entity(e, q, name, ctx),
                    Some((Found::Type(t), q)) => {
                        // A value parameter passed on is a value.
                        Arg::Type(self.type_of_found(Found::Type(t), q))
                    }
                    None => Arg::Type(self.resolve_type_name(name, ctx)),
                }
            }
            TemplateArgument::Type(t) => Arg::Type(self.resolve_type(t, ctx)),
            TemplateArgument::Expression(tokens) => {
                if let Some(name) = self.name_in(tokens.clone())
                    && let Some((found, q)) = self.resolve_name(&name, ctx)
                {
                    match found {
                        Found::Type(t) => return Arg::Type(self.type_of_found(Found::Type(t), q)),
                        Found::Entity(e) => {
                            let a = self.argument_of_entity(e, q, &name, ctx);
                            if !matches!(a, Arg::Dependent(..)) {
                                return a;
                            }
                        }
                    }
                }
                match self.evaluate(tokens.clone(), ctx) {
                    Ok(v) => Arg::Written(v, Rc::from(self.token_text(tokens.clone()))),
                    Err(_) => Arg::Dependent(tokens.clone(), ctx.scope),
                }
            }
            TemplateArgument::Pack(inner) => self.resolve_argument(inner, ctx),
        }
    }

    /// An entity named as a template argument: a type, a template, or a
    /// value.
    fn argument_of_entity(&mut self, e: EntityId, q: Rc<str>, name: &Name, ctx: &Context) -> Arg {
        match &self.entity(e).kind {
            EntityKind::Record(r) if r.parameters.is_some() && r.written_arguments.is_none() => {
                Arg::Template(r.first)
            }
            EntityKind::Alias(a) if a.parameters.is_some() => Arg::Template(e),
            EntityKind::Record(_) | EntityKind::Enumeration(_) | EntityKind::Alias(_) => {
                Arg::Type(self.type_of_found(Found::Entity(e), q))
            }
            EntityKind::TemplateParameter(p) if p.kind == ParameterKind::Template => {
                Arg::Template(e)
            }
            EntityKind::Variable(v)
                if v.parameters.is_some() && name.last().arguments.is_some() =>
            {
                let at = name.last().at;
                let written = name.last().arguments.clone().unwrap_or_default();
                let args = self.resolve_arguments(&written, ctx);
                match self.variable_template_value(e, &args, ctx) {
                    Ok(v) => {
                        let text = self.name_text(name, ctx);
                        Arg::Written(v, Rc::from(text))
                    }
                    Err(_) => Arg::Dependent(at..at + 1, ctx.scope),
                }
            }
            _ => {
                let at = name.last().at;
                match self.evaluate_name(name, ctx) {
                    Ok(v) => {
                        let text = self.name_text(name, ctx);
                        Arg::Written(v, Rc::from(text))
                    }
                    Err(_) => Arg::Dependent(at..at + 1, ctx.scope),
                }
            }
        }
    }

    /// The name a token range is, when it is just a name.
    pub(crate) fn name_in(&self, tokens: Tokens) -> Option<Name> {
        let slice = &self.tokens[tokens.clone()];
        let only_name = !slice.is_empty()
            && slice.iter().all(|t| {
                t.kind == TokenKind::Identifier || matches!(&*t.text, "::" | "<" | ">" | ",")
            })
            && slice[0].kind == TokenKind::Identifier
            || slice.first().is_some_and(|t| t.is("::"));
        if !only_name {
            return None;
        }
        match Parser::type_in(&self.tokens, tokens)? {
            TypeName::Named(n) => Some(n),
            _ => None,
        }
    }

    /// The text of a token range, the tokens separated as clang prints
    /// them.
    pub fn token_text(&self, tokens: Tokens) -> String {
        let mut out = String::new();
        let mut previous: Option<&str> = None;
        for t in &self.tokens[tokens] {
            if let Some(p) = previous
                && needs_space(p, &t.text)
            {
                out.push(' ');
            }
            out.push_str(&t.text);
            previous = Some(&t.text);
        }
        out
    }

    /// Whether a type depends on template parameters not known.
    pub fn is_dependent(&mut self, t: TypeId) -> bool {
        match self.ty(t).clone() {
            Type::Parameter(_)
            | Type::DependentName { .. }
            | Type::DependentArray { .. }
            | Type::Decltype(_) => true,
            Type::Builtin(_) | Type::Record(_) | Type::Enum(_) | Type::Unknown(_) => false,
            Type::InitList(items) => items.iter().any(|(i, _)| self.is_dependent(*i)),
            Type::Overloaded(_) => false,
            Type::Qualified { inner, .. }
            | Type::Pointer(inner)
            | Type::LValueReference(inner)
            | Type::RValueReference(inner)
            | Type::IncompleteArray(inner)
            | Type::Atomic(inner)
            | Type::ConstantArray { element: inner, .. }
            | Type::Vector { element: inner, .. } => self.is_dependent(inner),
            Type::MemberPointer { class, pointee } => {
                self.is_dependent(class) || self.is_dependent(pointee)
            }
            Type::Typedef { underlying, .. } => self.is_dependent(underlying),
            Type::Elaborated { named, .. } => self.is_dependent(named),
            Type::Substituted { replacement, .. } => self.is_dependent(replacement),
            Type::Specialization {
                aliased, arguments, ..
            } => match aliased {
                Some(a) => self.is_dependent(a),
                None => arguments.iter().any(|a| self.arg_is_dependent(a)) || true,
            },
            Type::Function {
                result, parameters, ..
            } => self.is_dependent(result) || parameters.iter().any(|p| self.is_dependent(*p)),
        }
    }

    /// Whether a type is dependent as a compiler's tools see it: it
    /// depends on template parameters, or names a class of a template's
    /// pattern (a member of the current instantiation), through pointers,
    /// references, arrays and qualifiers.
    pub fn is_pattern_dependent(&mut self, t: TypeId) -> bool {
        if self.is_dependent(t) {
            return true;
        }
        let t = self.canonical(t);
        match self.ty(t).clone() {
            Type::Record(r) => {
                if self.in_template_pattern(r) {
                    return true;
                }
                // A specialization for such a class: `reverse_iterator<It>`.
                let arguments = self.record(r).and_then(|rec| rec.arguments.clone());
                arguments.is_some_and(|args| {
                    super::instantiate::flatten(&args).iter().any(|a| match a {
                        Arg::Type(t) => self.is_pattern_dependent(*t),
                        _ => false,
                    })
                })
            }
            Type::Enum(e) => self.in_template_pattern(e),
            Type::Qualified { inner, .. }
            | Type::Pointer(inner)
            | Type::LValueReference(inner)
            | Type::RValueReference(inner)
            | Type::IncompleteArray(inner)
            | Type::ConstantArray { element: inner, .. } => self.is_pattern_dependent(inner),
            Type::Typedef { underlying, .. } => self.is_pattern_dependent(underlying),
            Type::Elaborated { named, .. } => self.is_pattern_dependent(named),
            Type::Substituted { replacement, .. } => self.is_pattern_dependent(replacement),
            _ => false,
        }
    }

    pub fn arg_is_dependent(&mut self, a: &Arg) -> bool {
        match a {
            Arg::Type(t) => self.is_dependent(*t),
            Arg::Value(_) | Arg::Written(..) => false,
            Arg::Template(t) => matches!(self.entity(*t).kind, EntityKind::TemplateParameter(_)),
            Arg::Pack(items) => items.iter().any(|i| self.arg_is_dependent(i)),
            Arg::Dependent(..) => true,
        }
    }

    /// The class a type names, if it names one.
    pub fn record_of(&mut self, t: TypeId) -> Option<EntityId> {
        let c = self.canonical(t);
        let c = self.unqualified(c);
        match *self.ty(c) {
            Type::Record(r) => Some(r),
            _ => None,
        }
    }

    /// Evaluates a constant name.
    pub fn evaluate_name(&mut self, name: &Name, ctx: &Context) -> Result<Value, EvalError> {
        match self.resolve_name(name, ctx) {
            Some((Found::Entity(e), _)) => self.value_of(e, ctx),
            _ => Err(EvalError::Unknown),
        }
    }
}

/// The tokens inside a range's outer parentheses, or the range.
fn inner_of(tokens: &[crate::Token], range: Tokens) -> Tokens {
    if range.end > range.start + 1 && tokens[range.start].is("(") && tokens[range.end - 1].is(")") {
        range.start + 1..range.end - 1
    } else {
        range
    }
}

/// The identifiers a type as written names, in its names, its template
/// arguments, and the expressions in it (`decltype(C)`).
fn type_identifiers(tokens: &[crate::Token], t: &TypeName, out: &mut Vec<Rc<str>>) {
    let words = |range: &Tokens, out: &mut Vec<Rc<str>>| {
        expression_identifiers(&tokens[range.clone()], out)
    };
    match t {
        TypeName::Named(n) | TypeName::Elaborated(_, n) => name_identifiers(tokens, n, out),
        TypeName::Qualified(_, i)
        | TypeName::Pointer(i)
        | TypeName::LvalueReference(i)
        | TypeName::RvalueReference(i)
        | TypeName::Pack(i) => type_identifiers(tokens, i, out),
        TypeName::Array(i, size) => {
            type_identifiers(tokens, i, out);
            if let Some(size) = size {
                words(size, out);
            }
        }
        TypeName::MemberPointer(n, i) => {
            name_identifiers(tokens, n, out);
            type_identifiers(tokens, i, out);
        }
        TypeName::Function(f) => {
            type_identifiers(tokens, &f.result, out);
            for p in &f.parameters {
                type_identifiers(tokens, &p.ty, out);
            }
        }
        TypeName::Decltype(range) | TypeName::Transform(_, range) => words(range, out),
        _ => {}
    }
}

/// The identifiers a name names, with those of its template arguments.
fn name_identifiers(tokens: &[crate::Token], n: &Name, out: &mut Vec<Rc<str>>) {
    for p in &n.parts {
        if let UnqualifiedName::Identifier(i) = &p.name {
            out.push(i.clone());
        }
        for a in p.arguments.iter().flatten() {
            argument_identifiers(tokens, a, out);
        }
    }
}

fn argument_identifiers(tokens: &[crate::Token], a: &TemplateArgument, out: &mut Vec<Rc<str>>) {
    match a {
        TemplateArgument::Type(t) => type_identifiers(tokens, t, out),
        TemplateArgument::Expression(range) => expression_identifiers(&tokens[range.clone()], out),
        // An expansion inside is expanded by its own `...`.
        TemplateArgument::Pack(_) => {}
    }
}

/// The identifiers an expression's tokens name, leaving out those an
/// expansion inside it consumes: an item followed by its own `...` (or a
/// fold), and the operand of `sizeof...`. Those packs are expanded there,
/// not by a `...` around the expression.
fn expression_identifiers(tokens: &[crate::Token], out: &mut Vec<Rc<str>>) {
    let mut start = 0;
    while start < tokens.len() {
        // One comma-separated item at this level.
        let mut end = start;
        let mut expansion = false;
        while end < tokens.len() && tokens[end].text.as_ref() != "," {
            match tokens[end].text.as_ref() {
                "..." if end == 0 || tokens[end - 1].text.as_ref() != "sizeof" => {
                    expansion = true;
                    end += 1;
                }
                _ => end = group_end(tokens, end).unwrap_or(end) + 1,
            }
        }
        if !expansion {
            let mut i = start;
            while i < end {
                let t = &tokens[i];
                if t.text.as_ref() == "sizeof"
                    && tokens.get(i + 1).is_some_and(|t| t.text.as_ref() == "...")
                {
                    // `sizeof...(X)` or `sizeof...X`: the count of X.
                    i = match tokens.get(i + 2) {
                        Some(t) if t.text.as_ref() == "(" => {
                            group_end(tokens, i + 2).unwrap_or(i + 2) + 1
                        }
                        _ => i + 3,
                    };
                    continue;
                }
                if t.kind == TokenKind::Identifier {
                    out.push(t.text.clone());
                }
                match group_end(tokens, i) {
                    Some(close) if close > i => {
                        expression_identifiers(&tokens[i + 1..close], out);
                        i = close + 1;
                    }
                    _ => i += 1,
                }
            }
        }
        start = end + 1;
    }
}

/// Where a bracketed group opening at `open` closes: `(`, `[` and `{`, and
/// a `<` after a name when a `>` closes it before its enclosing group does.
fn group_end(tokens: &[crate::Token], open: usize) -> Option<usize> {
    let opener = tokens.get(open)?.text.as_ref();
    let angle = opener == "<" && open > 0 && tokens[open - 1].kind == TokenKind::Identifier;
    if !matches!(opener, "(" | "[" | "{") && !angle {
        return None;
    }
    let mut stack: Vec<&str> = vec![];
    let mut i = open;
    while i < tokens.len() {
        let text = tokens[i].text.as_ref();
        match text {
            "(" | "[" | "{" => stack.push(text),
            "<" if i > 0 && tokens[i - 1].kind == TokenKind::Identifier => stack.push("<"),
            ")" | "]" | "}" => {
                // Unclosed angles inside were comparisons.
                while stack.last() == Some(&"<") {
                    stack.pop();
                }
                stack.pop()?;
            }
            ">" | ">>" => {
                for _ in 0..text.len() {
                    if stack.last() == Some(&"<") {
                        stack.pop();
                    }
                }
            }
            _ => {}
        }
        if stack.is_empty() {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Whether clang's printer puts a space between two tokens.
fn needs_space(previous: &str, next: &str) -> bool {
    let word = |s: &str| {
        s.chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '"' || c == '\'')
    };
    if matches!(next, "," | ")" | "]" | ">" | "::" | "(" | "[" | ".") {
        return false;
    }
    if matches!(previous, "(" | "[" | "<" | "::" | "." | "~" | "!") {
        return false;
    }
    if previous == "," {
        return true;
    }
    if word(previous) && word(next) {
        return true;
    }
    if next == "<" {
        return false;
    }
    true
}
