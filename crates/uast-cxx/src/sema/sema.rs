use std::collections::HashMap;
use std::rc::Rc;

use super::{
    Entity, EntityId, EntityKind, Object, ObjectId, Record, ScopeTable, Specializations, Type,
    TypeId,
};
use crate::Token;
use crate::syntax::Attribute;

/// A translation unit read with its meaning: what each declaration
/// declares, what each name it uses names, what its types are and how
/// classes are laid out, as a compiler's front end knows them.
///
/// Templates are specialized when asked about, so most questions take
/// `&mut self`.
pub struct Sema {
    pub tokens: Vec<Token>,
    pub entities: Vec<Entity>,
    pub(crate) types: Vec<Type>,
    pub(crate) type_ids: HashMap<Type, TypeId>,
    pub(crate) canonical: Vec<Option<TypeId>>,
    /// Scopes by their first declaration: namespaces, classes'
    /// definitions, enumerations.
    pub(crate) scopes: HashMap<EntityId, ScopeTable>,
    /// Each class's or enumeration's definition, by its first declaration.
    pub(crate) definitions: HashMap<EntityId, EntityId>,
    /// Class templates' specializations, by the template's first
    /// declaration.
    pub(crate) specializations: HashMap<EntityId, Specializations>,
    /// The entity a declaration defining a type in place declares, by its
    /// first token: `struct { ... } x;`.
    pub(crate) defined_at: HashMap<usize, EntityId>,
    /// Classes whose bases are being worked out, whose members' lookup
    /// must not look in their bases yet.
    pub(crate) resolving_bases: Vec<EntityId>,
    pub(crate) layouts: HashMap<EntityId, Rc<super::Layout>>,
    pub(crate) values: HashMap<EntityId, Option<super::Value>>,
    pub(crate) resolved_bases: HashMap<EntityId, Rc<[TypeId]>>,
    /// Which of each class's resolved bases are virtual.
    pub(crate) virtual_bases: HashMap<EntityId, Rc<[bool]>>,
    /// A member class of a class template defined outside it
    /// (`template <class T> struct A<T>::B { ... };`): the parameters its
    /// template header gives, which stand for the enclosing template's.
    pub(crate) outer_parameters: HashMap<EntityId, Vec<EntityId>>,
    /// Calls of functions not `constexpr` the evaluator has run: a value
    /// worked out with one is not a constant expression.
    pub(crate) nonconstant_calls: usize,
    /// The aliases whose types are being resolved: not yet declared to
    /// the names in them, so that `using Error = Error;` in a class names
    /// the `Error` outside it.
    pub(crate) declaring_aliases: Vec<EntityId>,
    /// The class template specializations whose partial specialization
    /// is being chosen, one inside another, each with the incomplete
    /// class its name stands for meanwhile, once named.
    pub(crate) specializing: Vec<(EntityId, Rc<[super::Arg]>, Option<EntityId>)>,
    /// Constant function calls being run, one inside another.
    pub(crate) calls: usize,
    /// Converting constructors being tried for a user-defined
    /// conversion: inside one, only standard conversions rank.
    pub(crate) converting: usize,
    /// Functions defined out of the scope that declares them, whose
    /// bodies go to their declarations once all are declared.
    pub(crate) out_of_class: Vec<EntityId>,
    /// Each definition written out of the scope that declares it whose
    /// body was given to that declaration, with the declaration: the
    /// declaration is the function, and the definition says where its
    /// body is written.
    pub(crate) attached: HashMap<EntityId, EntityId>,
    /// The aliases function bodies declare, by the scope each is declared
    /// in and the token of its name. Each is a scope of its own, inside
    /// that one, so that it is seen only after it in its block.
    pub(crate) local_aliases: HashMap<(EntityId, usize), EntityId>,
    /// The template arguments a function template specialization's body
    /// was lowered with, kept on the scope of each class it defines, so
    /// the class is laid out and read for that specialization.
    pub(crate) local_class_envs: HashMap<EntityId, Rc<super::Env>>,
    /// The files the unit's tokens were read from, by their file number.
    pub files: Rc<[crate::SourceFile]>,
    /// The file the unit was preprocessed from, when it is known.
    pub main_file: Option<crate::FileId>,
    /// The tokens a `#line` directive moved, by index.
    pub presumed_lines: Rc<HashMap<usize, crate::PresumedLine>>,
    /// While a constant evaluation reads a default argument, whose
    /// source-location builtins name a call it does not know.
    pub(crate) reading_default: bool,
    /// The locals constant evaluation declares, by scope, declaring token
    /// and declared type: one function template's body run for two
    /// specializations declares two.
    pub(crate) local_variables: HashMap<(EntityId, usize, TypeId), EntityId>,
    /// Each class template's guides made from its constructors, for class
    /// template argument deduction.
    pub(crate) implicit_guides: HashMap<EntityId, Rc<[EntityId]>>,
    /// Functions whose `auto` results are being deduced, against
    /// recursion.
    pub(crate) deducing_returns: Vec<EntityId>,
    /// `auto` results the lowering deduced from a body, by the definition
    /// and its template arguments spelled.
    pub(crate) deduced_results: HashMap<(EntityId, String), TypeId>,
    /// The `requires` clause each template was declared with, by the
    /// template (a partial specialization, a function, a class).
    pub(crate) constraints: HashMap<EntityId, crate::syntax::Tokens>,
    /// The type-constraint each constrained template parameter was
    /// declared with (`C` or `C<U>` of `template <C<U> T>`).
    pub(crate) type_constraints: HashMap<EntityId, crate::syntax::Tokens>,
    /// For each variable template specialization declared from outside
    /// its template's scope (`template <> int n::v<A> = 1;`), a stand-in
    /// with its parameters whose parent is where it was written: its
    /// header and arguments are read there, its initializer in the
    /// template's scope, its own parent.
    pub(crate) header_scopes: HashMap<EntityId, EntityId>,
    /// Each concept's parameters and the constraint defining it.
    pub(crate) concepts: HashMap<EntityId, (Rc<[EntityId]>, crate::syntax::Tokens)>,
    /// Names an expression can use that no declaration here shows, the
    /// latest last: a requires-expression's parameters, and the locals of
    /// the body being lowered, each tagged with the lexical scope that owns it.
    pub(crate) named_types: Vec<(EntityId, Rc<str>, TypeId)>,
    /// Friend functions declared or defined in their classes: kept with
    /// the class, found only by argument-dependent lookup.
    pub(crate) hidden_friends: std::collections::HashSet<EntityId>,
    /// Friend function declarations that a namespace-scope definition
    /// defines: each is that definition's function, whose body is written
    /// at namespace scope.
    pub(crate) friend_definitions: HashMap<EntityId, EntityId>,
    /// Lambdas' closure classes, by the lambda's `[`, the scope it is read
    /// in and its template arguments spelled.
    pub(crate) closures: HashMap<(usize, EntityId, String), EntityId>,
    /// Block scopes opened while lowering function bodies, memoized by
    /// `(parent, open_token, env_spelling)` so return-type deduction and full
    /// lowering of the same specialization share block-local tag identities
    /// while distinct specializations get distinct block scopes.
    pub(crate) block_scopes: HashMap<(EntityId, usize, String), EntityId>,
    /// Stable record entities for block-local elaborated tags, keyed by
    /// `(block_scope, tag_name)`, so reopening a block resets lookup visibility
    /// while preserving the tag's identity once its declaration is reached.
    pub(crate) block_tags: HashMap<(EntityId, Rc<str>), EntityId>,
    /// When resolving a lazy local alias, the reference's token index so block
    /// lookup only sees block-local tags declared before that reference.
    pub(crate) block_lookup_pos: Option<usize>,
    /// Functions defined out of an explicit specialization of a class
    /// template (`template <> int A<int>::f()`, or a member of `template <>
    /// struct A<int>`): each with the class it names and where it is
    /// written.
    pub(crate) specialized_members: Vec<(EntityId, crate::syntax::Name, EntityId)>,
    /// The enumerations whose enumerators' values are being worked out:
    /// inside one, its enumerators are not yet of its type.
    pub(crate) enumerating: Vec<EntityId>,
    /// Constants of class type, each distinct value once.
    pub(crate) objects: Vec<Object>,
    /// Alias templates whose default arguments are being read.
    pub(crate) defaulting: Vec<EntityId>,
    /// Spell template parameters by their place, not their name, so two
    /// declarations of one template spell their signatures alike.
    pub(crate) parameters_by_place: bool,
    /// Spell type names with inline namespaces, so two declarations whose
    /// parameters lie in different inline namespaces spell apart.
    pub(crate) linkage_spellings: bool,
    /// Whether a specialization prints its template's full name.
    pub(crate) qualify_templates: bool,
    /// What an unnamed class or enumeration is called where a name is
    /// printed (`(anonymous struct at a.h:3:5)`, or the typedef that
    /// names it); `(anonymous)` when it has no entry.
    pub unnamed: HashMap<EntityId, Rc<str>>,
    /// Where a declaration is written, when that is not its semantic
    /// parent: `struct std::hash<X> { ... };` written at file scope.
    pub lexical: HashMap<EntityId, EntityId>,
    pub(crate) object_ids: HashMap<Object, ObjectId>,
    /// Using-declarations being followed, against cycles.
    pub(crate) following: Vec<EntityId>,
    /// Functions whose types are being resolved to compare
    /// redeclarations, against a `decltype` that names its own overloads.
    pub(crate) typing_functions: Vec<EntityId>,
}

impl Sema {
    /// Reads the meaning of a parsed translation unit's declarations.
    pub fn new(unit: crate::Unit) -> Sema {
        let mut sema = Sema {
            tokens: unit.tokens,
            entities: vec![Entity {
                kind: EntityKind::Unit,
                name: Rc::from(""),
                parent: None,
                at: None,
                attributes: Rc::from(Vec::<Attribute>::new()),
                children: vec![],
                pattern: None,
            }],
            types: vec![],
            type_ids: HashMap::new(),
            canonical: vec![],
            scopes: HashMap::new(),
            definitions: HashMap::new(),
            specializations: HashMap::new(),
            defined_at: HashMap::new(),
            resolving_bases: vec![],
            layouts: HashMap::new(),
            values: HashMap::new(),
            resolved_bases: HashMap::new(),
            virtual_bases: HashMap::new(),
            outer_parameters: HashMap::new(),
            calls: 0,
            nonconstant_calls: 0,
            declaring_aliases: vec![],
            specializing: vec![],
            converting: 0,
            out_of_class: vec![],
            attached: HashMap::new(),
            local_aliases: HashMap::new(),
            local_class_envs: HashMap::new(),
            files: unit.files.clone(),
            main_file: unit.main_file,
            presumed_lines: unit.presumed_lines.clone(),
            reading_default: false,
            local_variables: HashMap::new(),
            implicit_guides: HashMap::new(),
            deducing_returns: vec![],
            deduced_results: HashMap::new(),
            constraints: HashMap::new(),
            type_constraints: HashMap::new(),
            header_scopes: HashMap::new(),
            concepts: HashMap::new(),
            named_types: vec![],
            hidden_friends: std::collections::HashSet::new(),
            friend_definitions: HashMap::new(),
            closures: HashMap::new(),
            block_scopes: HashMap::new(),
            block_tags: HashMap::new(),
            block_lookup_pos: None,
            specialized_members: vec![],
            enumerating: vec![],
            objects: vec![],
            defaulting: vec![],
            parameters_by_place: false,
            linkage_spellings: false,
            qualify_templates: false,
            unnamed: HashMap::new(),
            lexical: HashMap::new(),
            object_ids: HashMap::new(),
            following: vec![],
            typing_functions: vec![],
        };
        sema.scopes.insert(EntityId::UNIT, ScopeTable::default());
        let mut builder = super::Builder::default();
        for declaration in unit.declarations {
            builder.declare(&mut sema, declaration, EntityId::UNIT, EntityId::UNIT, None);
        }
        sema.attach_definitions();
        sema
    }

    pub fn entity(&self, id: EntityId) -> &Entity {
        &self.entities[id.index()]
    }

    pub(crate) fn entity_mut(&mut self, id: EntityId) -> &mut Entity {
        &mut self.entities[id.index()]
    }

    pub(crate) fn push(&mut self, entity: Entity) -> EntityId {
        let id = EntityId(self.entities.len() as u32);
        self.entities.push(entity);
        id
    }

    pub fn record(&self, id: EntityId) -> Option<&Record> {
        match &self.entity(id).kind {
            EntityKind::Record(r) => Some(r),
            _ => None,
        }
    }

    pub(crate) fn record_mut(&mut self, id: EntityId) -> Option<&mut Record> {
        match &mut self.entity_mut(id).kind {
            EntityKind::Record(r) => Some(r),
            _ => None,
        }
    }

    /// The type a description names, made once.
    pub fn intern(&mut self, ty: Type) -> TypeId {
        if let Some(&id) = self.type_ids.get(&ty) {
            return id;
        }
        let id = TypeId(self.types.len() as u32);
        self.types.push(ty.clone());
        self.canonical.push(None);
        self.type_ids.insert(ty, id);
        id
    }

    /// How many types have been made.
    pub fn type_count(&self) -> usize {
        self.types.len()
    }

    pub fn ty(&self, id: TypeId) -> &Type {
        &self.types[id.index()]
    }

    /// The definition of the class or enumeration a declaration declares.
    pub fn definition(&self, id: EntityId) -> Option<EntityId> {
        match &self.entity(id).kind {
            EntityKind::Record(r) => {
                if r.defined {
                    return Some(id);
                }
                self.definitions.get(&r.first).copied()
            }
            EntityKind::Enumeration(e) => {
                if e.defined {
                    return Some(id);
                }
                self.definitions.get(&self.first_enum(id)).copied()
            }
            _ => None,
        }
    }

    pub(crate) fn first_enum(&self, id: EntityId) -> EntityId {
        let e = self.entity(id);
        let Some(parent) = e.parent else { return id };
        let scope = self.scope_key(parent);
        self.scopes
            .get(&scope)
            .and_then(|t| t.names.get(&e.name))
            .and_then(|ids| {
                ids.iter()
                    .copied()
                    .find(|i| matches!(self.entity(*i).kind, EntityKind::Enumeration(_)))
            })
            .unwrap_or(id)
    }

    /// Whether `e` has C language linkage: the innermost linkage
    /// specification around it is `extern "C"` (an `extern "C++"` inside
    /// one gives C++'s back).
    pub(crate) fn c_linkage(&self, e: EntityId) -> bool {
        let mut current = self.entity(e).parent;
        while let Some(p) = current {
            if let EntityKind::Linkage(language) = self.entity(p).kind {
                return language == crate::syntax::LinkageLanguage::C;
            }
            current = self.entity(p).parent;
        }
        false
    }

    /// The key of the scope an entity's members are declared in: a
    /// namespace's first declaration, a linkage specification's
    /// enclosing scope, a class's definition.
    pub(crate) fn scope_key(&self, id: EntityId) -> EntityId {
        match &self.entity(id).kind {
            EntityKind::Namespace { first, .. } => *first,
            EntityKind::Linkage(_) => {
                self.scope_key(self.entity(id).parent.unwrap_or(EntityId::UNIT))
            }
            _ => id,
        }
    }

    /// The type bound to `ident` in `self.named_types` when its owning scope
    /// is `scope` or encloses `scope` through block scopes only, so caller
    /// locals never leak into unrelated declarations or callees.
    pub(crate) fn named_type_in(&self, scope: EntityId, ident: &str) -> Option<TypeId> {
        for &(owner, ref name, ty) in self.named_types.iter().rev() {
            if &**name != ident {
                continue;
            }
            let mut cur = Some(scope);
            while let Some(c) = cur {
                if c == owner {
                    return Some(ty);
                }
                if matches!(self.entity(c).kind, EntityKind::Block) {
                    cur = self.entity(c).parent;
                } else {
                    break;
                }
            }
        }
        None
    }
}
