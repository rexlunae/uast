//! Functions defined out of the class or namespace that declares them:
//! each definition's body, parameter names and template headers go to
//! the declaration it defines, so that a call of the declaration, and of
//! the declaration's copy in a class template's specialization, runs it.

use std::rc::Rc;

use super::{Context, EntityId, EntityKind, FunctionKind, Sema};
use crate::syntax::{Definition, TypeName};

impl Sema {
    /// Gives each function defined out of its scope's declarations its
    /// definition, or makes the definition a member when nothing declares
    /// it there.
    pub(crate) fn attach_definitions(&mut self) {
        self.attach_to_scopes();
        self.attach_to_specializations();
        self.link_friend_declarations();
    }

    /// Links each friend function declared without a body in a class to
    /// the namespace-scope definition that defines it, so that a call
    /// argument-dependent lookup finds before the definition runs that
    /// one function's body, in the scope it was written in.
    fn link_friend_declarations(&mut self) {
        let mut declarations = vec![];
        for i in 0..self.entities.len() {
            let id = EntityId(i as u32);
            if let Some(r) = self.record(id) {
                declarations.extend(r.friend_declarations.iter().copied());
            }
        }
        for f in declarations {
            self.link_friend(f);
        }
    }

    /// Links friend function declaration `f` to its namespace-scope
    /// definition, if it has one.
    pub(crate) fn link_friend(&mut self, f: EntityId) {
        if self.friend_definitions.contains_key(&f) {
            return;
        }
        let EntityKind::Function(func) = &self.entity(f).kind else {
            return;
        };
        // A function template's parameters stay its own: only a plain
        // function's declaration is its definition.
        if func.parameters.is_some() || matches!(func.definition, Definition::Body(_)) {
            return;
        }
        if let Some(definition) = self.friend_definition(f) {
            self.friend_definitions.insert(f, definition);
        }
    }

    /// The function a friend declaration `f` names: the namespace-scope
    /// definition it is linked to, else `f` itself.
    pub(crate) fn friend_definition_of(&self, f: EntityId) -> EntityId {
        self.friend_definitions.get(&f).copied().unwrap_or(f)
    }

    /// The namespace-scope definition of the friend function `decl`: the
    /// function of the same signature with a body in the namespace that
    /// encloses `decl`'s class.
    fn friend_definition(&mut self, decl: EntityId) -> Option<EntityId> {
        let class = self.entity(decl).parent?;
        self.record(class)?;
        let namespace = self.enclosing_namespace(class)?;
        let name = self.entity(decl).name.clone();
        let signature = self.signature(decl)?;
        let found = self.lookup_namespace_adl(namespace, &name, None);
        for candidate in found {
            for g in self.follow(candidate) {
                if g == decl {
                    continue;
                }
                let is_definition = matches!(
                    &self.entity(g).kind,
                    EntityKind::Function(func)
                        if matches!(func.definition, Definition::Body(_))
                            && func.kind == FunctionKind::Free
                            && func.parameters.is_none()
                );
                if is_definition && self.signature(g).as_ref() == Some(&signature) {
                    return Some(g);
                }
            }
        }
        None
    }

    /// The namespace an entity is in, through `extern "C"` blocks and
    /// enclosing classes.
    pub(crate) fn enclosing_namespace(&self, e: EntityId) -> Option<EntityId> {
        let mut current = self.entity(e).parent;
        while let Some(c) = current {
            match &self.entity(c).kind {
                EntityKind::Namespace { first, .. } => return Some(*first),
                EntityKind::Unit => return Some(EntityId::UNIT),
                EntityKind::Linkage(_) | EntityKind::Record(_) => current = self.entity(c).parent,
                _ => return None,
            }
        }
        None
    }

    /// Gives each member defined out of an explicit specialization its
    /// declaration in the class its name names: one the specialization
    /// declares, or the copy of the template's member a specialization
    /// made from the template has. One that names no such class, or no
    /// such member, is left without a declaration.
    fn attach_to_specializations(&mut self) {
        for (def, prefix, written_in) in std::mem::take(&mut self.specialized_members) {
            let ctx = Context::new(written_in, None);
            let t = self.resolve_type(&TypeName::Named(prefix), &ctx);
            let Some(r) = self.record_of(t) else { continue };
            let Some(class) = self.definition(r) else {
                continue;
            };
            self.instantiate_members(class);
            self.entity_mut(def).parent = Some(class);
            let name = self.entity(def).name.clone();
            let signature = self.signature(def);
            let members = self.lookup_member(class, &name);
            let found = members.into_iter().find(|g| {
                *g != def
                    && self.entity(*g).parent == Some(class)
                    && matches!(self.entity(*g).kind, EntityKind::Function(_))
                    && self.signature(*g) == signature
            });
            if let Some(decl) = found {
                self.attach(def, decl);
            }
        }
    }

    fn attach_to_scopes(&mut self) {
        for def in std::mem::take(&mut self.out_of_class) {
            let owner = self.entity(def).parent.expect("a scope");
            let name = self.entity(def).name.clone();
            let key = self.scope_key(owner);
            let namespace = match &self.entity(owner).kind {
                EntityKind::Namespace { first, .. } => Some(*first),
                EntityKind::Unit => Some(EntityId::UNIT),
                _ => None,
            };
            let declared: Vec<EntityId> = match namespace {
                // A qualified definition in a namespace finds a declaration
                // in its inline namespaces too.
                Some(first) => self.lookup_namespace_adl(first, &name, None),
                None => self
                    .scopes
                    .get(&key)
                    .and_then(|t| t.names.get(&name))
                    .cloned()
                    .unwrap_or_default(),
            }
            .into_iter()
            .filter(|g| match &self.entity(*g).kind {
                EntityKind::Function(f) => !matches!(f.definition, Definition::Body(_)),
                _ => false,
            })
            .collect();
            let signature = self.signature(def);
            let mut found = None;
            for g in &declared {
                if self.signature(*g) == signature {
                    found = Some(*g);
                    break;
                }
            }
            match found {
                Some(decl) => self.attach(def, decl),
                None => {
                    // Declared nowhere else: the definition is the member.
                    self.entity_mut(owner).children.push(def);
                    if let Some(t) = self.scopes.get_mut(&key) {
                        t.add(&name, def);
                    }
                }
            }
        }
    }

    /// Gives declaration `decl` the definition `def`: its body, its
    /// parameters' names (the declaration's default arguments kept) and
    /// its template headers.
    fn attach(&mut self, def: EntityId, decl: EntityId) {
        self.give_definition(def, decl);
        self.attached.insert(def, decl);
    }

    /// Gives declaration `decl` what `def` defines, without moving `def`
    /// to it: the definition is still its own declaration in its scope.
    fn give_definition(&mut self, def: EntityId, decl: EntityId) {
        let EntityKind::Function(given) = self.entity(def).kind.clone() else {
            return;
        };
        let EntityKind::Function(mut f) = self.entity(decl).kind.clone() else {
            return;
        };
        let ty = match (&*given.ty, &*f.ty) {
            (TypeName::Function(written), TypeName::Function(declared)) => {
                let mut ft = written.clone();
                for (p, q) in ft.parameters.iter_mut().zip(declared.parameters.iter()) {
                    if p.default.is_none() {
                        p.default = q.default.clone();
                    }
                }
                TypeName::Function(ft)
            }
            _ => (*given.ty).clone(),
        };
        f.ty = Rc::new(ty);
        f.definition = given.definition.clone();
        if given.trailing_requires.is_some() {
            f.trailing_requires = given.trailing_requires.clone();
        }
        if let Some(constraint) = self.constraints.remove(&def) {
            self.constraints.insert(decl, constraint);
        }
        // The definition's template parameters, with the defaults the
        // declaration gives them.
        for (q, d) in given
            .parameters
            .iter()
            .flatten()
            .zip(f.parameters.iter().flatten())
        {
            let EntityKind::TemplateParameter(declared) = self.entity(*d).kind.clone() else {
                continue;
            };
            if let EntityKind::TemplateParameter(p) = &mut self.entity_mut(*q).kind {
                if p.default_type.is_none() {
                    p.default_type = declared.default_type.clone();
                }
                if p.default_value.is_none() {
                    p.default_value = declared.default_value.clone();
                }
                if p.default_template.is_none() {
                    p.default_template = declared.default_template.clone();
                }
            }
        }
        f.parameters = given.parameters.clone();
        for q in given.parameters.iter().flatten() {
            self.entity_mut(*q).parent = Some(decl);
        }
        if let Some(header) = self.outer_parameters.remove(&def) {
            self.outer_parameters.insert(decl, header);
        }
        if let Some(written_in) = self.lexical.remove(&def) {
            self.lexical.insert(decl, written_in);
        }
        self.entity_mut(decl).kind = EntityKind::Function(f);
    }
}

impl Sema {
    /// The alias a function body declares at token `at` in `scope`, made
    /// once. It is a scope of its own inside `scope`: what is read after
    /// it in its block is read in it, and its type is read in `scope`, so
    /// `using T = T;` names the `T` from before.
    pub(crate) fn local_alias(
        &mut self,
        at: usize,
        name: Rc<str>,
        ty: TypeName,
        scope: EntityId,
    ) -> EntityId {
        if let Some(id) = self.local_aliases.get(&(scope, at)) {
            return *id;
        }
        let id = self.push(super::Entity {
            kind: EntityKind::Alias(Box::new(super::Alias {
                ty: Rc::new(ty),
                using: true,
                parameters: None,
            })),
            name: name.clone(),
            parent: Some(scope),
            at: Some(at),
            attributes: Rc::from(Vec::new()),
            children: vec![],
            pattern: None,
        });
        self.scopes.entry(id).or_default().add(&name, id);
        self.local_aliases.insert((scope, at), id);
        id
    }

    /// The using-declaration `using Q::name;` a function body declares at
    /// token `at` in `scope`, made once. Like a local alias, it is a scope
    /// of its own inside `scope`, where `name` is looked up as what `Q`
    /// declares by it from here on in its block.
    pub(crate) fn local_using(
        &mut self,
        at: usize,
        declarator: crate::syntax::UsingDeclarator,
        scope: EntityId,
    ) -> EntityId {
        if let Some(id) = self.local_aliases.get(&(scope, at)) {
            return *id;
        }
        let name: Rc<str> = match &declarator.name.last().name {
            crate::syntax::UnqualifiedName::Identifier(i) => i.clone(),
            _ => Rc::from(""),
        };
        let id = self.push(super::Entity {
            kind: EntityKind::Using(Rc::new(declarator)),
            name: name.clone(),
            parent: Some(scope),
            at: Some(at),
            attributes: Rc::from(Vec::new()),
            children: vec![],
            pattern: None,
        });
        self.scopes.entry(id).or_default().add(&name, id);
        self.local_aliases.insert((scope, at), id);
        id
    }

    /// Makes the scope of the block-scope using-declaration `id` also find
    /// `earlier`, an earlier one of the same block bringing in `name`.
    pub(crate) fn join_local_using(&mut self, id: EntityId, name: &Rc<str>, earlier: EntityId) {
        let table = self.scopes.entry(id).or_default();
        if !table.names.get(name).is_some_and(|f| f.contains(&earlier)) {
            table.add(name, earlier);
        }
    }

    /// The class a function body defines with the declaration in tokens
    /// `at..end` (`union U { ... };`), made once in a scope of its own
    /// inside `scope`, like a local alias: what is read after it in its
    /// block sees the class. Gives that scope, or none when the tokens do
    /// not read as one class's definition alone.
    pub(crate) fn local_class(
        &mut self,
        at: usize,
        end: usize,
        ctx: &super::Context,
    ) -> Option<EntityId> {
        let scope = ctx.scope;
        if let Some(id) = self.local_aliases.get(&(scope, at)) {
            return Some(*id);
        }
        let tokens = std::mem::take(&mut self.tokens);
        let parsed = crate::parser::Parser::declaration_in(&tokens, at..end);
        self.tokens = tokens;
        let declaration = parsed?;
        if !matches!(
            &declaration.kind,
            crate::syntax::DeclarationKind::Record {
                members: Some(_),
                name: Some(_),
                ..
            }
        ) {
            return None;
        }
        let id = self.push(super::Entity {
            kind: EntityKind::Block,
            name: Rc::from(""),
            parent: Some(scope),
            at: Some(at),
            attributes: Rc::from(Vec::new()),
            children: vec![],
            pattern: None,
        });
        self.scopes.entry(id).or_default();
        self.local_aliases.insert((scope, at), id);
        if let Some(env) = &ctx.env {
            self.local_class_envs.insert(id, env.clone());
        }
        let mut builder = super::Builder::default();
        builder.declare(self, declaration, id, id, None);
        self.attach_definitions();
        Some(id)
    }

    /// Whether `typedef` from token `start` declares one name, the token
    /// `named`, of the type the tokens between spell: no declarator other
    /// than the name (an array's, a function's, a second one), while a
    /// `decltype(...)`'s parentheses and a template's arguments are the
    /// type's own.
    pub(crate) fn simple_typedef(&self, start: usize, named: usize) -> bool {
        if named <= start + 1 || !self.tokens[named].is_identifier() {
            return false;
        }
        let mut angles = 0usize;
        let mut i = start + 1;
        while i < named {
            match &*self.tokens[i].text {
                "decltype" | "__typeof__" | "typeof"
                    if self.tokens.get(i + 1).is_some_and(|t| t.is("(")) =>
                {
                    let mut depth = 0usize;
                    let mut j = i + 1;
                    loop {
                        match &*self.tokens[j].text {
                            "(" => depth += 1,
                            ")" => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        j += 1;
                        if j >= named {
                            return false;
                        }
                    }
                    i = j;
                }
                "<" => angles += 1,
                ">" => angles = angles.saturating_sub(1),
                ">>" => angles = angles.saturating_sub(2),
                "," if angles > 0 => {}
                "(" | "[" | "," => return false,
                _ => {}
            }
            i += 1;
        }
        true
    }

    /// Whether `e` is an alias or constant a function body declares: a
    /// scope that holds itself.
    pub(crate) fn is_local_alias(&self, e: EntityId) -> bool {
        let name = &self.entity(e).name;
        matches!(
            self.entity(e).kind,
            EntityKind::Alias(_) | EntityKind::Variable(_)
        ) && self
            .scopes
            .get(&e)
            .and_then(|t| t.names.get(name))
            .is_some_and(|ids| ids.contains(&e))
    }

    /// The function whose body the scope `e` is in, past the aliases
    /// declared there; `e` itself when it is not such an alias.
    /// What `__func__` and `__FUNCTION__` (its name) or
    /// `__PRETTY_FUNCTION__` (its qualified name) hold in `scope`: empty
    /// outside a function.
    pub(crate) fn function_name_text(&mut self, scope: EntityId, pretty: bool) -> String {
        let f = self.past_local_aliases(scope);
        if !matches!(self.entity(f).kind, EntityKind::Function(_)) {
            return String::new();
        }
        if pretty {
            self.qualified_spelling(f)
        } else {
            self.entity(f).name.to_string()
        }
    }

    /// Opens (or reuses) a block scope nested under `parent` at token `at`
    /// for template arguments `env`, so return-type deduction and full
    /// lowering of the same specialization share block-local tags while
    /// distinct specializations get distinct block scopes.
    pub(crate) fn block_scope(
        &mut self,
        parent: EntityId,
        at: usize,
        env: Option<&super::Env>,
    ) -> EntityId {
        let key = (parent, at, self.env_spelling(env));
        if let Some(&id) = self.block_scopes.get(&key) {
            // Reset lookup visibility when re-entering a block (e.g. full
            // lowering after return-type deduction) so tags declared later in
            // the block do not hide earlier same-named variables; their stable
            // `EntityId`s are restored from `block_tags` at their declaration.
            self.scopes.remove(&id);
            return id;
        }
        let id = self.push(super::Entity {
            kind: EntityKind::Block,
            name: Rc::from(""),
            parent: Some(parent),
            at: Some(at),
            attributes: Rc::from(Vec::new()),
            children: vec![],
            pattern: None,
        });
        self.block_scopes.insert(key, id);
        id
    }

    pub(crate) fn past_local_aliases(&self, mut e: EntityId) -> EntityId {
        while self.is_local_alias(e) || matches!(self.entity(e).kind, EntityKind::Block) {
            match self.entity(e).parent {
                Some(p) => e = p,
                None => break,
            }
        }
        e
    }
}
