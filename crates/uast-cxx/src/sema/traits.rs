//! Built-in type traits: what `__is_constructible(T, Args...)` and the
//! other built-ins the standard library's traits are made of answer.

use std::collections::HashMap;
use std::rc::Rc;

use super::{
    Arg, Builtin, Category, Context, EntityId, EntityKind, Env, EvalError, FunctionKind, Sema,
    Type, TypeId,
};
use crate::syntax::{Access, Definition, Operator, RecordKind, RefQualifier, Tokens, TypeName};

/// A class's special member functions, as it declares them.
#[derive(Debug, Default, Clone)]
struct Specials {
    constructors: Vec<EntityId>,
    default: Option<EntityId>,
    copy: Option<EntityId>,
    moves: Option<EntityId>,
    copy_assign: Option<EntityId>,
    move_assign: Option<EntityId>,
    destructor: Option<EntityId>,
}

impl Sema {
    /// The value of a built-in type trait for its type arguments.
    pub fn type_trait(&mut self, name: &str, types: &[TypeId]) -> Result<bool, EvalError> {
        let first = *types.first().ok_or(EvalError::Unknown)?;
        let canonical = self.canonical(first);
        let unq = self.unqualified(canonical);
        let ty = self.ty(unq).clone();
        let builtin = match ty {
            Type::Builtin(b) => Some(b),
            _ => None,
        };
        let second = types.get(1).copied();
        Ok(match name {
            "__is_same" | "__is_same_as" => {
                let b = second.ok_or(EvalError::Unknown)?;
                self.canonical(b) == canonical
            }
            "__is_integral" => builtin.is_some_and(|b| b.is_integer()),
            "__is_floating_point" => builtin.is_some_and(floating),
            "__is_void" => builtin == Some(Builtin::Void),
            "__is_nullptr" => builtin == Some(Builtin::NullPtr),
            "__is_signed" => {
                builtin.is_some_and(|b| b.is_signed() && b.is_integer() || floating(b))
            }
            "__is_unsigned" => builtin.is_some_and(|b| b.is_integer() && !b.is_signed()),
            "__is_enum" => matches!(ty, Type::Enum(_)),
            "__is_scoped_enum" => match ty {
                Type::Enum(e) => {
                    let def = self.definition(e).unwrap_or(e);
                    matches!(&self.entity(def).kind, EntityKind::Enumeration(en) if en.scoped)
                }
                _ => false,
            },
            "__is_class" => self
                .record_kind(unq)
                .is_some_and(|k| k != RecordKind::Union),
            "__is_union" => self.record_kind(unq) == Some(RecordKind::Union),
            "__is_pointer" => matches!(ty, Type::Pointer(_)),
            "__is_const" => matches!(self.ty(canonical), Type::Qualified { constant: true, .. }),
            "__is_volatile" => matches!(self.ty(canonical), Type::Qualified { volatile: true, .. }),
            "__is_reference" => matches!(ty, Type::LValueReference(_) | Type::RValueReference(_)),
            "__is_lvalue_reference" => matches!(ty, Type::LValueReference(_)),
            "__is_rvalue_reference" => matches!(ty, Type::RValueReference(_)),
            "__is_array" => matches!(ty, Type::ConstantArray { .. } | Type::IncompleteArray(_)),
            "__is_bounded_array" => matches!(ty, Type::ConstantArray { .. }),
            "__is_unbounded_array" => matches!(ty, Type::IncompleteArray(_)),
            "__is_arithmetic" => {
                builtin.is_some_and(|b| b != Builtin::Void && b != Builtin::NullPtr)
            }
            "__is_fundamental" => builtin.is_some(),
            "__is_compound" => builtin.is_none(),
            "__is_function" => matches!(ty, Type::Function { .. }),
            "__is_member_pointer" => matches!(ty, Type::MemberPointer { .. }),
            "__is_member_function_pointer" | "__is_member_object_pointer" => match ty {
                Type::MemberPointer { pointee, .. } => {
                    let p = self.canonical(pointee);
                    let function = matches!(self.ty(p), Type::Function { .. });
                    function == (name == "__is_member_function_pointer")
                }
                _ => false,
            },
            "__is_scalar" => self.is_scalar(unq),
            "__is_object" => {
                !matches!(
                    ty,
                    Type::Function { .. } | Type::LValueReference(_) | Type::RValueReference(_)
                ) && builtin != Some(Builtin::Void)
            }
            "__is_referenceable" => builtin != Some(Builtin::Void),
            "__is_base_of" => {
                let derived = second.ok_or(EvalError::Unknown)?;
                match (self.record_of(first), self.record_of(derived)) {
                    (Some(b), Some(d)) => self.derives_from(d, b),
                    _ => false,
                }
            }
            "__is_empty" => match self.record_of(first) {
                Some(r) => self.is_empty_class(r),
                None => false,
            },
            "__is_polymorphic" => match self.record_of(first) {
                Some(r) => self
                    .definition(r)
                    .and_then(|d| self.layout(d))
                    .is_some_and(|l| l.dynamic),
                None => false,
            },
            "__is_abstract" => match self.record_of(first) {
                Some(r) => self.is_abstract(r),
                None => false,
            },
            "__is_final" | "__is_sealed" => match self.record_of(first) {
                Some(r) => self
                    .definition(r)
                    .and_then(|d| self.record(d))
                    .is_some_and(|d| d.final_),
                None => false,
            },
            "__has_virtual_destructor" => match self.record_of(first) {
                Some(r) => self.has_virtual_destructor(r),
                None => false,
            },
            "__is_aggregate" => match ty {
                Type::ConstantArray { .. } | Type::IncompleteArray(_) => true,
                Type::Record(r) => self.is_aggregate(r),
                _ => false,
            },
            "__is_standard_layout" => match self.record_of(first) {
                Some(r) => self.is_standard_layout_class(r, 0),
                None => self.is_scalar(unq) || matches!(ty, Type::ConstantArray { .. }),
            },
            "__is_trivially_copyable"
            | "__is_trivially_relocatable"
            | "__builtin_is_cpp_trivially_relocatable" => self.trivially_copyable(first),
            "__is_trivial" => {
                self.trivially_copyable(first) && self.trivially_constructible(first, &[])
            }
            "__is_pod" => {
                self.trivially_copyable(first) && self.trivially_constructible(first, &[])
            }
            "__is_literal" | "__is_literal_type" => true,
            "__has_unique_object_representations" => {
                builtin.is_some_and(|b| b.is_integer() && b != Builtin::Bool)
                    || matches!(ty, Type::Pointer(_) | Type::Enum(_))
            }
            "__is_constructible" | "__is_nothrow_constructible" => {
                self.constructible(first, &types[1..])
            }
            "__is_trivially_constructible" => {
                self.constructible(first, &types[1..])
                    && self.trivially_constructible(first, &types[1..])
            }
            "__is_assignable" | "__is_nothrow_assignable" => {
                self.assignable(first, second.ok_or(EvalError::Unknown)?)
            }
            "__is_trivially_assignable" => {
                let from = second.ok_or(EvalError::Unknown)?;
                self.assignable(first, from) && self.trivially_assignable(first, from)
            }
            "__is_destructible" | "__is_nothrow_destructible" => self.destructible(first),
            "__is_trivially_destructible" | "__has_trivial_destructor" => {
                self.trivially_destructible(first)
            }
            "__has_trivial_copy" => self.trivially_copy(first, false),
            "__has_trivial_assign" => self.trivially_copy(first, true),
            "__has_trivial_constructor" | "__has_trivial_default_constructor" => {
                self.trivially_constructible(first, &[])
            }
            "__is_convertible" | "__is_convertible_to" | "__is_nothrow_convertible" => {
                let to = second.ok_or(EvalError::Unknown)?;
                self.convertible(first, to)
            }
            "__reference_binds_to_temporary"
            | "__reference_constructs_from_temporary"
            | "__reference_converts_from_temporary"
            | "__is_layout_compatible"
            | "__is_pointer_interconvertible_base_of" => false,
            _ => return Err(EvalError::Unknown),
        })
    }

    fn record_kind(&self, t: TypeId) -> Option<RecordKind> {
        match self.ty(t) {
            Type::Record(r) => self.record(*r).map(|r| r.kind),
            _ => None,
        }
    }

    fn is_scalar(&self, t: TypeId) -> bool {
        match self.ty(t) {
            Type::Builtin(b) => *b != Builtin::Void,
            Type::Pointer(_) | Type::Enum(_) | Type::MemberPointer { .. } => true,
            _ => false,
        }
    }

    fn is_dynamic(&mut self, r: EntityId) -> bool {
        self.definition(r)
            .and_then(|d| self.layout(d))
            .is_some_and(|l| l.dynamic)
    }

    /// What a value of type `t` named by `declval<t>()` is: an lvalue for
    /// an lvalue reference, else an xvalue.
    fn declval(&mut self, t: TypeId) -> (TypeId, Category) {
        let c = self.canonical(t);
        match *self.ty(c) {
            Type::LValueReference(i) => (i, Category::LValue),
            Type::RValueReference(i) => (i, Category::XValue),
            _ => (t, Category::XValue),
        }
    }

    /// A class's special members, as declared.
    /// The constructors class definition `def` declares.
    pub(crate) fn declared_constructors(&mut self, def: EntityId) -> Vec<EntityId> {
        self.specials(def).constructors
    }

    fn specials(&mut self, def: EntityId) -> Specials {
        self.instantiate_members(def);
        let first = self.record(def).map(|r| r.first).unwrap_or(def);
        let mut s = Specials::default();
        for m in self.entity(def).children.clone() {
            let EntityKind::Function(f) = self.entity(m).kind.clone() else {
                continue;
            };
            let TypeName::Function(ft) = &*f.ty else {
                continue;
            };
            let ctx = self.context_of(m);
            let params: Vec<(TypeId, bool)> = ft
                .parameters
                .iter()
                .map(|p| (self.resolve_type(&p.ty, &ctx), p.default.is_some()))
                .collect();
            // Whether the one parameter is a reference to this class: Some
            // lvalue, or rvalue.
            let reference_to_self = |s: &mut Sema| -> Option<bool> {
                let required: Vec<&(TypeId, bool)> = params.iter().filter(|(_, d)| !d).collect();
                if params.is_empty() || required.len() > 1 {
                    return None;
                }
                let (t, _) = params[0];
                let c = s.canonical(t);
                let (referee, lvalue) = match *s.ty(c) {
                    Type::LValueReference(i) => (i, true),
                    Type::RValueReference(i) => (i, false),
                    _ => return None,
                };
                let r = s.record_of(referee)?;
                let rf = s.record(r).map(|r| r.first).unwrap_or(r);
                (rf == first).then_some(lvalue)
            };
            match f.kind {
                FunctionKind::Constructor => {
                    s.constructors.push(m);
                    if f.parameters.is_none() {
                        if params.iter().all(|(_, d)| *d) {
                            s.default.get_or_insert(m);
                        }
                        match reference_to_self(self) {
                            Some(true) => {
                                s.copy.get_or_insert(m);
                            }
                            Some(false) => {
                                s.moves.get_or_insert(m);
                            }
                            None => {}
                        }
                    }
                }
                FunctionKind::Destructor => s.destructor = Some(m),
                _ if &*self.entity(m).name == Operator::Assign.function_name()
                    && f.parameters.is_none() =>
                {
                    match reference_to_self(self) {
                        Some(true) => {
                            s.copy_assign.get_or_insert(m);
                        }
                        Some(false) => {
                            s.move_assign.get_or_insert(m);
                        }
                        None => {}
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub(crate) fn deleted(&self, f: EntityId) -> bool {
        matches!(&self.entity(f).kind,
            EntityKind::Function(func) if func.definition == Definition::Delete)
    }

    /// Whether a declared special member is provided by the user: declared
    /// and neither defaulted nor deleted.
    fn provided(&self, f: Option<EntityId>) -> bool {
        match f {
            Some(f) => match &self.entity(f).kind {
                EntityKind::Function(func) => {
                    !matches!(func.definition, Definition::Default | Definition::Delete)
                }
                _ => false,
            },
            None => false,
        }
    }

    /// Whether default-initializing an object of type `t` with static
    /// storage, which C++ zeroes first, runs no code and leaves every byte
    /// zero, as a `constinit` global of a class whose `constexpr`
    /// constructor sets its members to zero is: proved from the default
    /// constructor's member initializers (with an empty body) and the
    /// default member initializers, each a constant zero. Anything else,
    /// such as a constructor body with statements or a base initialized
    /// with arguments, is not proved.
    pub(crate) fn zero_constructed(&mut self, t: TypeId) -> bool {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match self.ty(u).clone() {
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                self.zero_constructed(element)
            }
            Type::Record(r) => {
                let Some(def) = self.definition(r) else {
                    return false;
                };
                if self.is_dynamic(def) {
                    return false;
                }
                let s = self.specials(def);
                let (initializers, ctor_ctx) = match s.default {
                    Some(d) if self.provided(Some(d)) => {
                        // Called with no arguments, not with defaults that
                        // may run code (`S(int n = bump())`).
                        if !self.takes_no_parameters(d) {
                            return false;
                        }
                        let Some(list) = self.zero_member_initializers(d) else {
                            return false;
                        };
                        (list, Some(self.context_of(d)))
                    }
                    Some(_) => (vec![], None),
                    None if !s.constructors.is_empty() => return false,
                    None => (vec![], None),
                };
                for b in self.bases(def).to_vec() {
                    if !self.zero_constructed(b) {
                        return false;
                    }
                }
                let mut named = 0;
                for m in self.entity(def).children.clone() {
                    let EntityKind::Field(f) = self.entity(m).kind.clone() else {
                        continue;
                    };
                    let ctx = self.context_of(m);
                    let ty = self.resolve_type(&f.ty, &ctx);
                    let name = self.entity(m).name.clone();
                    let zero = match initializers.iter().find(|(n, _)| *n == name) {
                        Some((_, tokens)) => {
                            named += 1;
                            let ctx = ctor_ctx.clone().unwrap_or(ctx);
                            self.zero_initial(ty, tokens.clone(), &ctx)
                        }
                        None => match f.default {
                            Some(tokens) => self.zero_initial(ty, tokens, &ctx),
                            None => self.zero_constructed(ty),
                        },
                    };
                    if !zero {
                        return false;
                    }
                }
                // An initializer naming no member (a base's) is not proved.
                named == initializers.len()
            }
            // A null data member pointer is not all zeros (Itanium's is
            // -1), so a member pointer is not proved.
            Type::Builtin(_) | Type::Pointer(_) | Type::Enum(_) | Type::Vector { .. } => true,
            Type::Atomic(inner) => self.zero_constructed(inner),
            _ => false,
        }
    }

    /// Whether initializing an object of type `t` from `tokens` (a member
    /// initializer's arguments, or a default member initializer) makes it
    /// all zeros and runs no code.
    fn zero_initial(&mut self, t: TypeId, tokens: Tokens, ctx: &Context) -> bool {
        let tokens = self.unbraced(tokens);
        if tokens.is_empty() {
            return self.zero_constructed(t);
        }
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match self.ty(u).clone() {
            // An aggregate of scalars all the way down, given only zeros:
            // whichever element each zero lands on, braces elided or not,
            // it is a scalar made zero.
            Type::Record(_) | Type::ConstantArray { .. } => {
                self.plain_aggregate(t) && self.only_zeros(tokens)
            }
            // A reference holds an address, never zero.
            Type::LValueReference(_) | Type::RValueReference(_) => false,
            _ => {
                if tokens.len() == 1 && self.tokens[tokens.start].is("nullptr") {
                    return true;
                }
                let calls = self.nonconstant_calls;
                let value = self.evaluate(tokens, ctx);
                self.nonconstant_calls == calls && value.is_ok_and(|v| v.integer() == Some(0))
            }
        }
    }

    /// Whether `t` is a scalar whose zero is all zero bytes (not a
    /// reference or a member pointer), or an aggregate made of such all
    /// the way down: no constructor declared, nothing virtual, and each
    /// default member initializer a zero.
    fn plain_aggregate(&mut self, t: TypeId) -> bool {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match self.ty(u).clone() {
            Type::ConstantArray { element, .. } => self.plain_aggregate(element),
            Type::Record(r) => {
                let Some(def) = self.definition(r) else {
                    return false;
                };
                if self.is_dynamic(def) {
                    return false;
                }
                let s = self.specials(def);
                if !s.constructors.is_empty() || s.default.is_some() {
                    return false;
                }
                for b in self.bases(def).to_vec() {
                    if !self.plain_aggregate(b) {
                        return false;
                    }
                }
                for m in self.entity(def).children.clone() {
                    let EntityKind::Field(f) = self.entity(m).kind.clone() else {
                        continue;
                    };
                    let ctx = self.context_of(m);
                    let ty = self.resolve_type(&f.ty, &ctx);
                    if !self.plain_aggregate(ty) {
                        return false;
                    }
                    // A member no zero lands on takes its default, which
                    // must be zero too.
                    if let Some(default) = f.default
                        && !self.zero_initial(ty, default, &ctx)
                    {
                        return false;
                    }
                }
                true
            }
            Type::Builtin(_) | Type::Pointer(_) | Type::Enum(_) | Type::Vector { .. } => true,
            _ => false,
        }
    }

    /// Whether `tokens` are only zero literals, braces and commas, as in
    /// `PTHREAD_MUTEX_INITIALIZER`'s `{ { 0, 0, 0 } }`.
    fn only_zeros(&self, tokens: Tokens) -> bool {
        tokens.clone().all(|i| {
            let t = &self.tokens[i];
            t.is("{") || t.is("}") || t.is(",") || t.is("nullptr") || t.is("false") || {
                let text = t.text.trim_end_matches(['u', 'U', 'l', 'L']);
                !text.is_empty() && text.chars().all(|ch| ch == '0')
            }
        })
    }

    /// Whether function `f` is declared with no parameters at all.
    fn takes_no_parameters(&mut self, f: EntityId) -> bool {
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return false;
        };
        let ctx = self.context_of(f);
        let t = self.resolve_type(&func.ty, &ctx);
        let c = self.canonical(t);
        matches!(self.ty(c), Type::Function { parameters, variadic: false, .. } if parameters.is_empty())
    }

    /// A user-provided default constructor's member initializers, each a
    /// name with its arguments' tokens, when its body is empty and every
    /// initializer is a plain name with arguments: `: a(0), b{}`.
    fn zero_member_initializers(&self, ctor: EntityId) -> Option<Vec<(Rc<str>, Tokens)>> {
        let EntityKind::Function(f) = &self.entity(ctor).kind else {
            return None;
        };
        let Definition::Body(tokens) = &f.definition else {
            return None;
        };
        let (mut i, end) = (tokens.start, tokens.end);
        let mut out = vec![];
        if self.tokens.get(i)?.is(":") {
            i += 1;
            loop {
                let name = self.tokens.get(i)?;
                if !name.is_identifier() {
                    return None;
                }
                let open = self.tokens.get(i + 1)?;
                if !(open.is("(") || open.is("{")) {
                    return None;
                }
                let mut depth = 0usize;
                let mut j = i + 1;
                loop {
                    let t = self.tokens.get(j)?;
                    if t.is("(") || t.is("{") || t.is("[") {
                        depth += 1;
                    } else if t.is(")") || t.is("}") || t.is("]") {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    } else if t.is("...") {
                        return None;
                    }
                    j += 1;
                }
                out.push((name.text.clone(), i + 2..j));
                i = j + 1;
                if self.tokens.get(i)?.is(",") {
                    i += 1;
                } else {
                    break;
                }
            }
        }
        // The body: `{ }` alone.
        (i + 2 == end && self.tokens[i].is("{") && self.tokens[i + 1].is("}")).then_some(out)
    }

    /// The classes a class's objects hold: its bases' and its data
    /// members', arrays looked through.
    fn subobject_types(&mut self, def: EntityId) -> Vec<TypeId> {
        let mut out: Vec<TypeId> = self.bases(def).to_vec();
        for m in self.entity(def).children.clone() {
            let EntityKind::Field(f) = self.entity(m).kind.clone() else {
                continue;
            };
            let ctx = self.context_of(m);
            let mut t = self.resolve_type(&f.ty, &ctx);
            loop {
                let c = self.canonical(t);
                let u = self.unqualified(c);
                match *self.ty(u) {
                    Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                        t = element
                    }
                    _ => break,
                }
            }
            out.push(t);
        }
        out
    }

    /// Whether a class is abstract: some pure virtual function among its
    /// subobjects has no overrider in a class that subobject is a base of.
    /// A shared virtual base is one subobject, overridden through any of
    /// the paths to it; a pure destructor makes only its own class
    /// abstract, as every class derived from it has a destructor of its own.
    fn is_abstract(&mut self, r: EntityId) -> bool {
        let Some(def) = self.definition(r) else {
            return false;
        };
        // Each subobject: its class's definition and the subobjects it is
        // a direct base of.
        let mut nodes: Vec<(EntityId, Vec<usize>)> = vec![(def, vec![])];
        let mut shared: HashMap<EntityId, usize> = HashMap::new();
        let mut next = 0;
        while next < nodes.len() {
            let here = nodes[next].0;
            if nodes.len() > super::interpreter::DEPTH * 64 {
                return false;
            }
            self.instantiate_members(here);
            let bases = self.bases(here).to_vec();
            let flags = self.virtual_flags(here);
            for (k, b) in bases.into_iter().enumerate() {
                let Some(br) = self.record_of(b) else {
                    continue;
                };
                let Some(bdef) = self.definition(br) else {
                    continue;
                };
                if flags.get(k).copied().unwrap_or(false) {
                    if let Some(&n) = shared.get(&bdef) {
                        nodes[n].1.push(next);
                        continue;
                    }
                    shared.insert(bdef, nodes.len());
                }
                nodes.push((bdef, vec![next]));
            }
            next += 1;
        }
        let declared: Vec<Vec<EntityId>> = nodes
            .iter()
            .map(|(d, _)| {
                self.entity(*d)
                    .children
                    .iter()
                    .copied()
                    .filter(|m| {
                        matches!(&self.entity(*m).kind, EntityKind::Function(f)
                            if f.kind != FunctionKind::Constructor && f.parameters.is_none())
                    })
                    .collect()
            })
            .collect();
        for (n, functions) in declared.iter().enumerate() {
            for &p in functions {
                let EntityKind::Function(f) = &self.entity(p).kind else {
                    continue;
                };
                if f.definition != Definition::Pure {
                    continue;
                }
                if f.kind == FunctionKind::Destructor {
                    if n == 0 {
                        return true;
                    }
                    continue;
                }
                // The subobjects this one is a base of, through any path.
                let mut above = vec![];
                let mut stack = nodes[n].1.clone();
                while let Some(a) = stack.pop() {
                    if !above.contains(&a) {
                        above.push(a);
                        stack.extend(nodes[a].1.iter().copied());
                    }
                }
                let name = self.entity(p).name.clone();
                let key = self.signature(p);
                let mut overridden = false;
                'search: for a in above {
                    for &m in &declared[a] {
                        if self.entity(m).name == name
                            && matches!(&self.entity(m).kind,
                                EntityKind::Function(g) if g.kind != FunctionKind::Destructor)
                            && self.signature(m) == key
                        {
                            overridden = true;
                            break 'search;
                        }
                    }
                }
                if !overridden {
                    return true;
                }
            }
        }
        false
    }

    /// Whether a class is standard-layout: no virtual functions or bases,
    /// one access for all its fields, standard-layout fields and bases and
    /// no references among them, fields declared in one class of its
    /// hierarchy, no base of the same type twice, and no base of its first
    /// field's type.
    fn is_standard_layout_class(&mut self, r: EntityId, depth: usize) -> bool {
        let Some(def) = self.definition(r) else {
            return false;
        };
        if depth > super::interpreter::DEPTH || self.is_dynamic(r) {
            return false;
        }
        self.instantiate_members(def);
        let Some(kind) = self.record(def).map(|d| d.kind) else {
            return false;
        };
        let mut access = if kind == RecordKind::Class {
            Access::Private
        } else {
            Access::Public
        };
        let mut field_access = None;
        let mut fields = vec![];
        for m in self.entity(def).children.clone() {
            match self.entity(m).kind.clone() {
                EntityKind::Access(a) => access = a,
                EntityKind::Field(f) => {
                    if *field_access.get_or_insert(access) != access {
                        return false;
                    }
                    let ctx = self.context_of(m);
                    let t = self.resolve_type(&f.ty, &ctx);
                    fields.push(t);
                }
                _ => {}
            }
        }
        for &t in &fields {
            let mut c = self.canonical(t);
            loop {
                let u = self.unqualified(c);
                match *self.ty(u) {
                    Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                        c = self.canonical(element)
                    }
                    Type::LValueReference(_) | Type::RValueReference(_) => return false,
                    _ => {
                        c = u;
                        break;
                    }
                }
            }
            if let Some(fr) = self.record_of(c)
                && !self.is_standard_layout_class(fr, depth + 1)
            {
                return false;
            }
        }
        // Every base subobject, its type and whether it declares fields.
        let mut subobjects = vec![];
        let mut stack: Vec<(TypeId, usize)> = self.bases(def).iter().map(|b| (*b, 0)).collect();
        while let Some((b, d)) = stack.pop() {
            let c = self.canonical(b);
            let c = self.unqualified(c);
            let Some(br) = self.record_of(c) else {
                return false;
            };
            if d > super::interpreter::DEPTH || !self.is_standard_layout_class(br, depth + 1) {
                return false;
            }
            if subobjects.iter().any(|(t, _)| *t == c) {
                return false;
            }
            let Some(bdef) = self.definition(br) else {
                return false;
            };
            let has_fields = self
                .entity(bdef)
                .children
                .iter()
                .any(|m| matches!(self.entity(*m).kind, EntityKind::Field(_)));
            subobjects.push((c, has_fields));
            stack.extend(self.bases(bdef).iter().map(|x| (*x, d + 1)));
        }
        let declaring =
            subobjects.iter().filter(|(_, f)| *f).count() + usize::from(!fields.is_empty());
        if declaring > 1 {
            return false;
        }
        if let Some(&first) = fields.first() {
            let c = self.canonical(first);
            let c = self.unqualified(c);
            if subobjects.iter().any(|(t, _)| *t == c) {
                return false;
            }
        }
        true
    }

    fn has_virtual_destructor(&mut self, r: EntityId) -> bool {
        let Some(def) = self.definition(r) else {
            return false;
        };
        let s = self.specials(def);
        if let Some(d) = s.destructor
            && matches!(&self.entity(d).kind, EntityKind::Function(f) if f.is_virtual)
        {
            return true;
        }
        for b in self.bases(def).iter() {
            if let Some(br) = self.record_of(*b)
                && self.has_virtual_destructor(br)
            {
                return true;
            }
        }
        false
    }

    fn is_aggregate(&mut self, r: EntityId) -> bool {
        let Some(def) = self.definition(r) else {
            return false;
        };
        let s = self.specials(def);
        s.constructors.is_empty() && !self.is_dynamic(def)
    }

    /// Whether `T(args...)` is a valid construction.
    fn constructible(&mut self, t: TypeId, args: &[TypeId]) -> bool {
        let c = self.canonical(t);
        match self.ty(c).clone() {
            Type::LValueReference(_) | Type::RValueReference(_) => match args {
                [a] => self.binds(t, *a),
                _ => false,
            },
            Type::Builtin(Builtin::Void) | Type::Function { .. } => false,
            Type::IncompleteArray(_) => false,
            Type::ConstantArray { element, .. } => {
                args.is_empty() && self.constructible(element, &[])
            }
            _ => match self.record_of(t) {
                Some(r) => self.class_constructible(r, args),
                None => match args {
                    [] => true,
                    [a] => self.convertible(*a, t),
                    _ => false,
                },
            },
        }
    }

    /// Whether a reference of type `r` binds to a `declval<a>()`.
    fn binds(&mut self, r: TypeId, a: TypeId) -> bool {
        let rc = self.canonical(r);
        let (referee, lvalue) = match *self.ty(rc) {
            Type::LValueReference(i) => (i, true),
            Type::RValueReference(i) => (i, false),
            _ => return false,
        };
        let (at, category) = self.declval(a);
        let referee_const = matches!(self.ty(referee), Type::Qualified { constant: true, .. });
        if lvalue && !referee_const && category != Category::LValue {
            return false;
        }
        if !lvalue && category == Category::LValue {
            // An rvalue reference binds an lvalue only through a conversion
            // to a temporary.
            let ru = self.unqualified(referee);
            let ac = self.canonical(at);
            let au = self.unqualified(ac);
            return ru != au && !self.related(ru, au) && self.convertible(a, referee);
        }
        let ru = self.unqualified(referee);
        let ac = self.canonical(at);
        let au = self.unqualified(ac);
        ru == au || self.related(ru, au) || self.convertible(a, referee)
    }

    /// Whether class `a` is class `b` or a base of it.
    fn related(&mut self, base: TypeId, derived: TypeId) -> bool {
        match (self.record_of(base), self.record_of(derived)) {
            (Some(b), Some(d)) => self.derives_from(d, b),
            _ => false,
        }
    }

    fn class_constructible(&mut self, r: EntityId, args: &[TypeId]) -> bool {
        let Some(def) = self.definition(r) else {
            return false;
        };
        let s = self.specials(def);
        let first = self.record(def).map(|r| r.first).unwrap_or(def);
        let same_class = match args {
            [a] => {
                let (at, _) = self.declval(*a);
                self.record_of(at)
                    .map(|x| self.record(x).map(|r| r.first).unwrap_or(x))
                    == Some(first)
            }
            _ => false,
        };
        let arguments: Vec<(TypeId, Category)> = args.iter().map(|a| self.declval(*a)).collect();
        if same_class && s.copy.is_none() && s.moves.is_none() {
            // The implicit copy or move constructor, deleted by a declared
            // move operation, or by a member that cannot be copied.
            if s.move_assign.is_some() {
                return false;
            }
            let rvalue = arguments[0].1 != Category::LValue;
            let (at, _) = arguments[0];
            let constant = {
                let c = self.canonical(at);
                matches!(self.ty(c), Type::Qualified { constant: true, .. })
            };
            for sub in self.subobject_types(def) {
                let sc = self.canonical(sub);
                if matches!(
                    self.ty(sc),
                    Type::LValueReference(_) | Type::RValueReference(_)
                ) {
                    continue;
                }
                let q = self.qualify(sub, constant, false);
                let a = if rvalue {
                    self.intern(Type::RValueReference(q))
                } else {
                    self.intern(Type::LValueReference(q))
                };
                if !self.constructible(sub, &[a]) {
                    return false;
                }
            }
            return true;
        }
        if s.constructors.is_empty() {
            if args.is_empty() {
                let subs = self.subobject_types(def);
                return subs.into_iter().all(|t| {
                    let c = self.canonical(t);
                    matches!(self.ty(c), Type::LValueReference(_)) || self.constructible(t, &[])
                });
            }
            // Aggregate initialization from parentheses.
            return false;
        }
        match self.choose(&s.constructors, None, &arguments) {
            Ok((f, _)) => !self.deleted(f),
            Err(_) => false,
        }
    }

    /// Whether `declval<T>() = declval<U>()` is valid.
    fn assignable(&mut self, t: TypeId, u: TypeId) -> bool {
        let (target, category) = self.declval(t);
        let c = self.canonical(target);
        if matches!(self.ty(c), Type::Qualified { constant: true, .. }) {
            return self.record_of(target).is_some() && self.class_assignable(target, u);
        }
        match self.record_of(target) {
            Some(_) => self.class_assignable(target, u),
            None => category == Category::LValue && self.convertible(u, target),
        }
    }

    fn class_assignable(&mut self, target: TypeId, u: TypeId) -> bool {
        let Some(r) = self.record_of(target) else {
            return false;
        };
        let Some(def) = self.definition(r) else {
            return false;
        };
        let s = self.specials(def);
        let found = self.lookup_member(def, Operator::Assign.function_name());
        let mut candidates = vec![];
        for f in found {
            for f in self.follow(f) {
                if matches!(self.entity(f).kind, EntityKind::Function(_)) {
                    candidates.push(f);
                }
            }
        }
        let arg = self.declval(u);
        let first = self.record(def).map(|r| r.first).unwrap_or(def);
        let same_class = self
            .record_of(arg.0)
            .map(|x| self.record(x).map(|r| r.first).unwrap_or(x))
            == Some(first);
        if same_class && s.copy_assign.is_none() && s.move_assign.is_none() {
            // The implicit assignment, deleted by a declared move
            // constructor or a member that cannot be assigned.
            if s.moves.is_some() {
                return false;
            }
            if candidates.is_empty() {
                return true;
            }
        }
        if candidates.is_empty() {
            return false;
        }
        match self.choose(&candidates, None, &[arg]) {
            Ok((f, _)) => !self.deleted(f),
            Err(_) => same_class,
        }
    }

    fn destructible(&mut self, t: TypeId) -> bool {
        let c = self.canonical(t);
        match self.ty(c).clone() {
            Type::LValueReference(_) | Type::RValueReference(_) => true,
            Type::Builtin(Builtin::Void) | Type::Function { .. } | Type::IncompleteArray(_) => {
                false
            }
            _ => match self.record_of(t) {
                Some(r) => match self.definition(r) {
                    Some(def) => {
                        let s = self.specials(def);
                        !s.destructor.is_some_and(|d| self.deleted(d))
                    }
                    None => false,
                },
                None => true,
            },
        }
    }

    fn trivially_destructible(&mut self, t: TypeId) -> bool {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match self.ty(u).clone() {
            Type::LValueReference(_) | Type::RValueReference(_) => true,
            Type::ConstantArray { element, .. } => self.trivially_destructible(element),
            Type::Record(r) => {
                let Some(def) = self.definition(r) else {
                    return false;
                };
                let s = self.specials(def);
                if self.provided(s.destructor) || s.destructor.is_some_and(|d| self.deleted(d)) {
                    return false;
                }
                if let Some(d) = s.destructor
                    && matches!(&self.entity(d).kind, EntityKind::Function(f) if f.is_virtual)
                {
                    return false;
                }
                let subs = self.subobject_types(def);
                subs.into_iter().all(|t| self.trivially_destructible(t))
            }
            Type::Builtin(Builtin::Void) | Type::Function { .. } => false,
            _ => true,
        }
    }

    /// Whether a class's copy constructor (or assignment) is trivial.
    fn trivially_copy(&mut self, t: TypeId, assign: bool) -> bool {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match self.ty(u).clone() {
            Type::ConstantArray { element, .. } => self.trivially_copy(element, assign),
            Type::Record(r) => {
                let Some(def) = self.definition(r) else {
                    return false;
                };
                if self.is_dynamic(def) {
                    return false;
                }
                let s = self.specials(def);
                let member = if assign { s.copy_assign } else { s.copy };
                if self.provided(member) {
                    return false;
                }
                let subs = self.subobject_types(def);
                subs.into_iter().all(|t| self.trivially_copy(t, assign))
            }
            _ => true,
        }
    }

    fn trivially_move(&mut self, t: TypeId, assign: bool) -> bool {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match self.ty(u).clone() {
            Type::ConstantArray { element, .. } => self.trivially_move(element, assign),
            Type::Record(r) => {
                let Some(def) = self.definition(r) else {
                    return false;
                };
                if self.is_dynamic(def) {
                    return false;
                }
                let s = self.specials(def);
                let (member, copy) = if assign {
                    (s.move_assign, s.copy_assign)
                } else {
                    (s.moves, s.copy)
                };
                // Without a move, a move copies.
                let used = member.or(copy);
                if self.provided(used) {
                    return false;
                }
                let subs = self.subobject_types(def);
                subs.into_iter().all(|t| self.trivially_move(t, assign))
            }
            _ => true,
        }
    }

    fn trivially_copyable(&mut self, t: TypeId) -> bool {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match self.ty(u).clone() {
            Type::LValueReference(_) | Type::RValueReference(_) | Type::Function { .. } => false,
            Type::Builtin(Builtin::Void) => false,
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                self.trivially_copyable(element)
            }
            Type::Record(_) => {
                self.trivially_destructible(t)
                    && self.trivially_copy(t, false)
                    && self.trivially_copy(t, true)
                    && self.trivially_move(t, false)
                    && self.trivially_move(t, true)
            }
            _ => true,
        }
    }

    pub(crate) fn trivially_constructible(&mut self, t: TypeId, args: &[TypeId]) -> bool {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match self.ty(u).clone() {
            Type::Record(r) => {
                let Some(def) = self.definition(r) else {
                    return false;
                };
                match args {
                    [] => {
                        if self.is_dynamic(def) {
                            return false;
                        }
                        let s = self.specials(def);
                        if self.provided(s.default)
                            || (s.default.is_none() && !s.constructors.is_empty())
                        {
                            return false;
                        }
                        // A default member initializer makes the default
                        // constructor do something.
                        let initialized = self.entity(def).children.iter().any(|&m| {
                            matches!(&self.entity(m).kind, EntityKind::Field(f) if f.default.is_some())
                        });
                        if initialized {
                            return false;
                        }
                        let subs = self.subobject_types(def);
                        subs.into_iter()
                            .all(|t| self.trivially_constructible(t, &[]))
                    }
                    [a] => {
                        let (at, category) = self.declval(*a);
                        let same = self
                            .record_of(at)
                            .map(|x| self.record(x).map(|r| r.first).unwrap_or(x))
                            == self.record(r).map(|x| x.first);
                        if !same {
                            return false;
                        }
                        if category == Category::LValue {
                            self.trivially_copy(t, false)
                        } else {
                            self.trivially_move(t, false)
                        }
                    }
                    _ => false,
                }
            }
            Type::ConstantArray { element, .. } => {
                args.is_empty() && self.trivially_constructible(element, &[])
            }
            _ => args.len() <= 1,
        }
    }

    fn trivially_assignable(&mut self, t: TypeId, u: TypeId) -> bool {
        let (target, _) = self.declval(t);
        if self.record_of(target).is_none() {
            return true;
        }
        let (_, category) = self.declval(u);
        if category == Category::LValue {
            self.trivially_copy(target, true)
        } else {
            self.trivially_move(target, true)
        }
    }

    /// Whether `declval<From>()` converts implicitly to `To`.
    pub(crate) fn convertible(&mut self, from: TypeId, to: TypeId) -> bool {
        let tc = self.canonical(to);
        match self.ty(tc).clone() {
            Type::Builtin(Builtin::Void) => {
                let fc = self.canonical(from);
                return matches!(self.ty(fc), Type::Builtin(Builtin::Void));
            }
            Type::Function { .. } | Type::ConstantArray { .. } | Type::IncompleteArray(_) => {
                return false;
            }
            _ => {}
        }
        let fc = self.canonical(from);
        if matches!(self.ty(fc), Type::Builtin(Builtin::Void)) {
            return false;
        }
        let arg = self.declval(from);
        let ac = self.canonical(arg.0);
        let au = self.unqualified(ac);
        let target = self.remove_reference(tc);
        let target_u = self.unqualified(target);
        // A class converts through its converting constructors, and from a
        // class through its conversion functions.
        if let Some(r) = self.record_of(target_u)
            && au != target_u
            && !self.related(target_u, au)
        {
            if let Some(def) = self.definition(r) {
                let s = self.specials(def);
                let converting: Vec<EntityId> = s
                    .constructors
                    .iter()
                    .copied()
                    .filter(|c| !self.is_explicit(*c))
                    .collect();
                if !converting.is_empty()
                    && let Ok((f, _)) = self.choose(&converting, None, &[arg])
                {
                    return !self.deleted(f);
                }
            }
            return self.converts_by_function(ac, arg.1, target_u);
        }
        if self.record_of(au).is_some() && au != target_u && !self.related(target_u, au) {
            return self.converts_by_function(ac, arg.1, target_u);
        }
        let to_value = self.remove_reference(to);
        if matches!(
            self.ty(tc),
            Type::LValueReference(_) | Type::RValueReference(_)
        ) {
            return self.binds(to, from);
        }
        self.rank_conversion(to_value, arg)
    }

    fn rank_conversion(&mut self, to: TypeId, arg: (TypeId, Category)) -> bool {
        self.rank(to, arg).is_some()
    }

    /// Whether a class has a conversion function to a type.
    /// Whether an object of class type `class` (its `const` kept) of
    /// category `category` converts to a type by a conversion function.
    pub(crate) fn converts_by_function(
        &mut self,
        class: TypeId,
        category: Category,
        to: TypeId,
    ) -> bool {
        self.conversion_function(class, category, to).is_some()
    }

    /// The conversion function an object of class type `object` (its
    /// `const` kept) of category `category` converts to the unqualified
    /// type `to` by, with the template arguments it is made for. One that
    /// cannot run on the object (non-`const` on a `const` one, `&` on an
    /// rvalue, `&&` on an lvalue) is not a candidate; of the rest, one to
    /// `to` itself is better than a template whose result is its own
    /// parameter, and then one whose `const` matches the object's.
    /// Whether `class` is a class with no conversion function and no
    /// bases that could give one: no built-in operator takes it.
    pub(crate) fn converts_to_nothing(&mut self, class: TypeId) -> bool {
        let Some(r) = self.record_of(class) else {
            return false;
        };
        let Some(def) = self.definition(r) else {
            return false;
        };
        if let EntityKind::Record(rec) = &self.entity(def).kind
            && !rec.bases.is_empty()
        {
            return false;
        }
        self.instantiate_members(def);
        !self.entity(def).children.clone().into_iter().any(|m| {
            matches!(&self.entity(m).kind, EntityKind::Function(f) if f.kind == FunctionKind::Conversion)
        })
    }

    pub(crate) fn conversion_function(
        &mut self,
        object: TypeId,
        category: Category,
        to: TypeId,
    ) -> Option<(EntityId, Option<Rc<Env>>)> {
        let (constant, candidates) = self.conversion_candidates(object, category)?;
        // The best so far: `(const_mismatch, ref_mismatch, qual_conv, template)`
        // (matching C++ [over.match.best]: implicit object conversion, then
        // second standard conversion on the result, then non-template over
        // template) and the chosen function with its template arguments.
        let mut best_rank: Option<(bool, bool, bool, bool)> = None;
        let mut best_fn: Option<(EntityId, Option<Rc<Env>>)> = None;
        for (m, own_const, ru, ctx) in candidates {
            let EntityKind::Function(f) = self.entity(m).kind.clone() else {
                continue;
            };
            let ref_mismatch = matches!(
                &*f.ty,
                TypeName::Function(ft)
                    if category != Category::LValue
                        && ft.reference == Some(RefQualifier::Lvalue)
            );
            let found = if ru == to {
                Some((false, false, ctx.env.clone()))
            } else if let (Type::Pointer(to_inner), Type::Pointer(ru_inner)) =
                (self.ty(to).clone(), self.ty(ru).clone())
                && self.qualifies(to_inner, ru_inner, true)
            {
                Some((false, true, ctx.env.clone()))
            } else if let Type::Parameter(p) = *self.ty(ru)
                && f.parameters.as_ref().is_some_and(|ps| ps.contains(&p))
            {
                let mut env = ctx.env.as_deref().cloned().unwrap_or_default();
                env.bindings.insert(p, Arg::Type(to));
                Some((true, false, Some(Rc::new(env))))
            } else {
                None
            };
            let Some((template, qual_conv, env)) = found else {
                continue;
            };
            let rank = (own_const != constant, ref_mismatch, qual_conv, template);
            if best_rank.is_none_or(|b| rank < b) {
                best_rank = Some(rank);
                best_fn = Some((m, env));
            }
        }
        best_fn
    }

    /// The one type, not a class, that an object's conversion functions
    /// that are not templates convert it to: what a built-in operator
    /// takes it as. `None` when there are none or several.
    pub(crate) fn sole_conversion(&mut self, object: TypeId, category: Category) -> Option<TypeId> {
        let (_, candidates) = self.conversion_candidates(object, category)?;
        let mut to: Option<TypeId> = None;
        for (m, _, ru, _) in candidates {
            if matches!(&self.entity(m).kind, EntityKind::Function(f) if f.parameters.is_some())
                || self.record_of(ru).is_some()
                || self.is_dependent(ru)
            {
                continue;
            }
            match to {
                Some(t) if t != ru => return None,
                _ => to = Some(ru),
            }
        }
        to
    }

    /// The conversion functions that can run on an object of type
    /// `object` (its `const` kept) and category `category`: each with
    /// whether it is `const`, its result without reference or
    /// qualifiers, and its context; and whether the object is `const`.
    #[allow(clippy::type_complexity)]
    fn conversion_candidates(
        &mut self,
        object: TypeId,
        category: Category,
    ) -> Option<(bool, Vec<(EntityId, bool, TypeId, super::Context)>)> {
        let oc = self.canonical(object);
        let oc = self.remove_reference(oc);
        let oc = self.canonical(oc);
        let constant = matches!(*self.ty(oc), Type::Qualified { constant: true, .. });
        let class = self.unqualified(oc);
        let r = self.record_of(class)?;
        let def = self.definition(r)?;
        let mut out = vec![];
        self.class_conversions(def, constant, category, &mut out, 0);
        Some((constant, out))
    }

    /// The conversion functions of class `def` and, those of its own not
    /// hiding them, of its bases: `std::true_type`'s `operator bool` in
    /// `std::is_same<int, int>`.
    fn class_conversions(
        &mut self,
        def: EntityId,
        constant: bool,
        category: Category,
        out: &mut Vec<(EntityId, bool, TypeId, super::Context)>,
        depth: usize,
    ) {
        if depth > 64 {
            return;
        }
        self.instantiate_members(def);
        let derived = out.len();
        for m in self.entity(def).children.clone() {
            let EntityKind::Function(f) = self.entity(m).kind.clone() else {
                continue;
            };
            if f.kind != FunctionKind::Conversion || self.deleted(m) {
                continue;
            }
            let TypeName::Function(ft) = &*f.ty else {
                continue;
            };
            let own_const = ft.qualifiers.constant;
            if constant && !own_const {
                continue;
            }
            match ft.reference {
                // A `const &` one binds an rvalue too, unless volatile.
                Some(RefQualifier::Lvalue)
                    if category != Category::LValue && (!own_const || ft.qualifiers.volatile) =>
                {
                    continue;
                }
                Some(RefQualifier::Rvalue) if category == Category::LValue => continue,
                _ => {}
            }
            let ctx = self.context_of(m);
            let result = self.resolve_type(&ft.result, &ctx);
            let rc = self.canonical(result);
            let rc = self.remove_reference(rc);
            let ru = self.unqualified(rc);
            // One a derived class declares to the same type hides it.
            if out[..derived].iter().any(|(_, _, t, _)| *t == ru) {
                continue;
            }
            out.push((m, own_const, ru, ctx));
        }
        let found = out.len();
        for b in self.bases(def).iter().copied().collect::<Vec<_>>() {
            let Some(r) = self.record_of(b) else { continue };
            let Some(base) = self.definition(r) else {
                continue;
            };
            if base == def {
                continue;
            }
            let mut inherited = out[..found].to_vec();
            self.class_conversions(base, constant, category, &mut inherited, depth + 1);
            for c in inherited.into_iter().skip(found) {
                if !out.iter().any(|o| o.0 == c.0) {
                    out.push(c);
                }
            }
        }
    }

    pub(crate) fn is_explicit(&self, f: EntityId) -> bool {
        let at = self.entity(f).at.unwrap_or(0);
        // `explicit` is written among the specifiers just before the name.
        (at.saturating_sub(4)..at).any(|i| self.tokens.get(i).is_some_and(|t| t.is("explicit")))
    }
}

fn floating(b: Builtin) -> bool {
    !b.is_integer() && b != Builtin::Void && b != Builtin::NullPtr
}
