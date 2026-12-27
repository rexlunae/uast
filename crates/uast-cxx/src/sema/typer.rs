//! The types of expressions, as `decltype` and `sizeof` read them:
//! operators on built-in types, overloaded operators and calls resolved
//! among their candidates, function templates' arguments deduced.

use std::collections::HashMap;
use std::rc::Rc;

use super::evaluator::{character, number};
use super::{
    Arg, Builtin, Category, Context, EntityId, EntityKind, Env, EvalError, Evaluator, FoldOperator,
    Found, FunctionKind, Operand, ParameterKind, Sema, Type, TypeId,
};
use crate::Parser;
use crate::TokenKind;
use crate::syntax::{AssignOperator, BinaryOperator, Operator, TemplateArgument, Tokens, TypeName};

type Result<T> = std::result::Result<T, EvalError>;
type Typed = (TypeId, Category);
/// An operator overload resolution's choice: the function (none for a
/// built-in candidate), its result type, whether it is a member, and its
/// template arguments.
type ChosenOperator = (Option<EntityId>, TypeId, bool, Option<Rc<Env>>);

/// Reads one expression's tokens for its type.
pub(crate) struct Typer<'s> {
    pub ev: Evaluator<'s>,
    /// The declared type of the data member the last member access
    /// named, and where that access ended.
    pub member: Option<(TypeId, usize)>,
}

impl Sema {
    /// The type `decltype(e)` gives for the expression `tokens`: a name's
    /// declared type, or the expression's type made a reference by its
    /// category.
    pub fn decltype(&mut self, tokens: Tokens, ctx: &Context) -> Result<TypeId> {
        // A local or parameter's name: its declared type.
        if tokens.len() == 1 && self.tokens[tokens.start].kind == TokenKind::Identifier {
            let ident = self.tokens[tokens.start].text.clone();
            if let Some(t) = self.named_type_in(ctx.scope, &ident) {
                return self.checked(t);
            }
            if let Some(t) = self.function_parameter(&ident, ctx) {
                return self.checked(t?);
            }
        }
        if let Some(name) = self.name_in(tokens.clone())
            && let Some((Found::Entity(e), _)) = self.resolve_name(&name, ctx)
        {
            match &self.entity(e).kind {
                EntityKind::Variable(_) | EntityKind::Field(_) => {
                    let t = self.declared_type(e);
                    return self.checked(t);
                }
                _ => {}
            }
        }
        let end = tokens.end;
        let mut typer = Typer {
            ev: Evaluator {
                sema: self,
                pos: tokens.start,
                end,
                ctx: ctx.clone(),
                locals: Rc::default(),
                dry: false,
                this: None,
            },
            member: None,
        };
        let (t, category) = typer.expression()?;
        if typer.ev.pos != end {
            return Err(EvalError::Unknown);
        }
        // `decltype(a.b)` is the member's declared type.
        if let Some((declared, at)) = typer.member
            && at == end
            && self.member_access(tokens)
        {
            return self.checked(declared);
        }
        let t = self.checked(t)?;
        Ok(match category {
            Category::LValue => self.intern(Type::LValueReference(t)),
            Category::XValue => self.intern(Type::RValueReference(t)),
            Category::PRValue => t,
        })
    }

    /// Whether an expression is a class member access, `a.b` or `p->b`, not
    /// parenthesized and not an operand of an operator.
    fn member_access(&self, tokens: Tokens) -> bool {
        let mut depth = 0i32;
        let mut access = false;
        for i in tokens.clone() {
            let t = &self.tokens[i];
            match &*t.text {
                "(" | "[" | "{" => {
                    if depth == 0 && i == tokens.start && t.is("(") {
                        return false;
                    }
                    depth += 1;
                }
                ")" | "]" | "}" => depth -= 1,
                "." | "->" if depth == 0 => access = true,
                "::" | "<" | ">" | "template" => {}
                _ if depth > 0 || t.kind == TokenKind::Identifier => {}
                _ => return false,
            }
        }
        access && self.tokens[tokens.end - 1].kind == TokenKind::Identifier
    }

    fn checked(&mut self, t: TypeId) -> Result<TypeId> {
        if self.is_dependent(t) {
            return Err(EvalError::Dependent);
        }
        if self.type_failed(t) {
            return Err(EvalError::Unknown);
        }
        Ok(t)
    }

    /// An expression's type, without references, and its category.
    pub fn expression_type(&mut self, tokens: Tokens, ctx: &Context) -> Result<Typed> {
        let end = tokens.end;
        let mut t = Typer {
            ev: Evaluator {
                sema: self,
                pos: tokens.start,
                end,
                ctx: ctx.clone(),
                locals: Rc::default(),
                dry: false,
                this: None,
            },
            member: None,
        };
        let v = t.expression()?;
        if t.ev.pos != end {
            return Err(EvalError::Unknown);
        }
        Ok(v)
    }

    /// A variable's or data member's type as declared, `auto` worked out
    /// from its initializer.
    pub fn declared_type(&mut self, e: EntityId) -> TypeId {
        let ctx = self.context_of(e);
        self.declared_type_in(e, &ctx)
    }

    /// [`declared_type`](Self::declared_type), read in `ctx`: a variable
    /// template's for its specialization's arguments.
    pub fn declared_type_in(&mut self, e: EntityId, ctx: &Context) -> TypeId {
        let (ty, init) = match &self.entity(e).kind {
            EntityKind::Variable(v) => (v.ty.clone(), v.initializer.clone()),
            EntityKind::Field(f) => (f.ty.clone(), None),
            _ => return self.type_of_entity(e),
        };
        let ctx = ctx.clone();
        let (auto, constant) = match &*ty {
            TypeName::Auto => (true, false),
            TypeName::Qualified(q, inner) if matches!(**inner, TypeName::Auto) => {
                (true, q.constant)
            }
            _ => (false, false),
        };
        if auto && let Some(init) = init.clone() {
            let constexpr = matches!(&self.entity(e).kind,
                EntityKind::Variable(v) if v.constexpr);
            let init = self.unbraced(init);
            if let Ok((t, _)) = self.expression_type(init, &ctx) {
                let t = self.decay(t);
                return self.qualify(t, constant || constexpr, false);
            }
        }
        let mut t = self.resolve_type(&ty, &ctx);
        // `T x[] = {...}`: the bound is the initializer's count.
        if let Some(init) = init
            && let Some(bounded) = self.bounded_by_initializer(t, init, &ctx)
        {
            t = bounded;
        }
        // `constexpr` makes an object `const`; a reference stays as it is.
        let constexpr = matches!(&self.entity(e).kind, EntityKind::Variable(v) if v.constexpr);
        if constexpr {
            let c = self.canonical(t);
            if !matches!(
                self.ty(c),
                Type::LValueReference(_) | Type::RValueReference(_)
            ) {
                return self.qualify(t, true, false);
            }
        }
        t
    }

    /// How many `element`s a braced list's `items` initialize, where an
    /// element that is an array takes its own elements from the items
    /// after it with their braces elided: `int a[][2] = {1, 2, 3, 4}` has
    /// two. `widths` says how many items each stands for (a pack
    /// expansion's elements).
    pub(crate) fn elided_count(
        &mut self,
        element: TypeId,
        items: &[Tokens],
        widths: &[u64],
    ) -> Option<u64> {
        let c = self.canonical(element);
        let u = self.unqualified(c);
        if !matches!(self.ty(u), Type::ConstantArray { .. }) {
            return Some(widths.iter().sum());
        }
        // Each item as many times as it stands for: a pack expansion's
        // elements, none for an empty pack.
        let flat: Vec<Tokens> = items
            .iter()
            .zip(widths)
            .flat_map(|(r, &w)| std::iter::repeat_n(r.clone(), w as usize))
            .collect();
        let (mut i, mut n) = (0, 0);
        while i < flat.len() {
            let before = i;
            self.elided_consume(element, &flat, &mut i);
            // An element that takes no item, `int[][0]` from `{1}`: the
            // list has more initializers than the array takes.
            if i == before {
                return None;
            }
            n += 1;
        }
        Some(n)
    }

    /// Moves `i` past the items one `t` takes from a brace-elided list.
    fn elided_consume(&mut self, t: TypeId, items: &[Tokens], i: &mut usize) {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        let r = items[*i].clone();
        if let Type::ConstantArray { element, size } = *self.ty(u)
            && !self.tokens[r.start].is("{")
            && !self.string_for_array(r, element)
        {
            for _ in 0..size {
                if *i >= items.len() {
                    break;
                }
                self.elided_consume(element, items, i);
            }
            return;
        }
        *i += 1;
    }

    /// Whether `r` is a string literal, or adjacent ones, that an array of
    /// `element`s is initialized from as a whole.
    pub(crate) fn string_for_array(&mut self, r: Tokens, element: TypeId) -> bool {
        let c = self.canonical(element);
        let u = self.unqualified(c);
        matches!(self.ty(u), Type::Builtin(_))
            && !r.is_empty()
            && r.clone().all(|i| self.tokens[i].kind == TokenKind::String)
    }

    /// An array of unknown bound given its bound by an initializer: the
    /// count of a braced list's items, or a string's characters and its
    /// terminator.
    fn bounded_by_initializer(&mut self, t: TypeId, init: Tokens, ctx: &Context) -> Option<TypeId> {
        let c = self.canonical(t);
        let (u, constant, volatile) = match *self.ty(c) {
            Type::Qualified {
                inner,
                constant,
                volatile,
            } => (inner, constant, volatile),
            _ => (c, false, false),
        };
        let Type::IncompleteArray(element) = *self.ty(u) else {
            return None;
        };
        let before = init
            .start
            .checked_sub(1)
            .map(|i| self.tokens[i].text.clone());
        let inner = if before.as_deref() == Some("{") {
            Some(init.clone())
        } else if init.len() >= 2
            && self.tokens[init.start].is("{")
            && self.tokens[init.end - 1].is("}")
        {
            Some(init.start + 1..init.end - 1)
        } else {
            None
        };
        let size = match inner {
            // Its items, around template argument lists; a trailing `,`
            // ends the last.
            Some(r) => {
                let items: Vec<Tokens> = self
                    .split_items(r, ctx.scope)
                    .into_iter()
                    .filter(|item| !item.is_empty())
                    .collect();
                let widths: Vec<u64> = items
                    .iter()
                    .map(|item| {
                        if item.len() > 1 && self.tokens[item.end - 1].is("...") {
                            let arg = TemplateArgument::Expression(item.start..item.end - 1);
                            let packs = self.packs_in_argument(&arg, ctx);
                            packs.first().map(|(_, n)| *n as u64).unwrap_or(1)
                        } else {
                            1
                        }
                    })
                    .collect();
                self.elided_count(element, &items, &widths)?
            }
            None if init
                .clone()
                .all(|i| self.tokens[i].kind == TokenKind::String) =>
            {
                init.clone()
                    .map(|i| string_length(&self.tokens[i].text))
                    .sum::<u64>()
                    + 1
            }
            None => return None,
        };
        let array = self.intern(Type::ConstantArray { element, size });
        Some(if constant || volatile {
            self.qualify(array, constant, volatile)
        } else {
            array
        })
    }

    /// A type as a value of it is passed by value: arrays and functions as
    /// pointers, without its top `const` and `volatile`.
    pub(crate) fn decay(&mut self, t: TypeId) -> TypeId {
        let c = self.canonical(t);
        let c = self.remove_reference(c);
        let u = self.unqualified(c);
        match *self.ty(u) {
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                self.intern(Type::Pointer(element))
            }
            Type::Function { .. } => self.intern(Type::Pointer(u)),
            _ => {
                let r = self.remove_reference(t);
                match *self.ty(r) {
                    Type::Qualified { inner, .. } => inner,
                    _ => r,
                }
            }
        }
    }

    fn builtin(&mut self, b: Builtin) -> TypeId {
        self.intern(Type::Builtin(b))
    }

    /// The type a value of an integer or enumeration type is promoted to.
    pub(crate) fn promote(&mut self, t: TypeId) -> TypeId {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        match *self.ty(u) {
            Type::Builtin(b) if b.is_integer() && b.size_align().0 < 4 => {
                self.builtin(Builtin::Int)
            }
            Type::Builtin(Builtin::Bool) => self.builtin(Builtin::Int),
            Type::Enum(e) => {
                let def = self.definition(e).unwrap_or(e);
                let written = matches!(&self.entity(def).kind,
                    EntityKind::Enumeration(en) if en.underlying.is_some());
                if written {
                    let under = self.enum_underlying(e);
                    self.promote(under)
                } else {
                    self.builtin(Builtin::Int)
                }
            }
            _ => u,
        }
    }

    /// The type the usual arithmetic conversions give two operands.
    pub(crate) fn arithmetic(&mut self, a: TypeId, b: TypeId) -> TypeId {
        let a = self.promote(a);
        let b = self.promote(b);
        let (Type::Builtin(x), Type::Builtin(y)) = (self.ty(a).clone(), self.ty(b).clone()) else {
            return a;
        };
        let floating = |b: Builtin| !b.is_integer() && b != Builtin::Void && b != Builtin::NullPtr;
        if floating(x) || floating(y) {
            let rank = |b: Builtin| match b {
                Builtin::LongDouble | Builtin::Float128 => 4,
                Builtin::Double => 3,
                Builtin::Float => 2,
                _ if b.is_integer() => 0,
                _ => 1,
            };
            return if rank(x) >= rank(y) { a } else { b };
        }
        if x == y {
            return a;
        }
        let (sx, sy) = (x.size_align().0, y.size_align().0);
        let size = sx.max(sy);
        let unsigned = (sx == size && !x.is_signed()) || (sy == size && !y.is_signed());
        let b = match (size, unsigned) {
            (4, false) => Builtin::Int,
            (4, true) => Builtin::UnsignedInt,
            (8, false) if x == Builtin::LongLong || y == Builtin::LongLong => Builtin::LongLong,
            (8, false) => Builtin::Long,
            (8, true) if x == Builtin::UnsignedLongLong || y == Builtin::UnsignedLongLong => {
                Builtin::UnsignedLongLong
            }
            (8, true) => Builtin::UnsignedLong,
            (_, false) => Builtin::Int128,
            (_, true) => Builtin::UnsignedInt128,
        };
        self.builtin(b)
    }

    /// The namespaces and classes argument-dependent lookup looks in for a
    /// type.
    fn associated(&mut self, t: TypeId, out: &mut Vec<EntityId>) {
        let c = self.canonical(t);
        let c = self.remove_reference(c);
        let mut u = self.unqualified(c);
        while let Type::Pointer(p) | Type::ConstantArray { element: p, .. } = *self.ty(u) {
            let p = self.canonical(p);
            u = self.unqualified(p);
        }
        let entity = match *self.ty(u) {
            Type::Record(r) => r,
            Type::Enum(e) => e,
            _ => return,
        };
        if out.contains(&entity) {
            return;
        }
        out.push(entity);
        let mut parent = self.entity(entity).parent;
        while let Some(p) = parent {
            if matches!(
                self.entity(p).kind,
                EntityKind::Namespace { .. } | EntityKind::Unit
            ) {
                if !out.contains(&p) {
                    out.push(p);
                }
                break;
            }
            parent = self.entity(p).parent;
        }
        // A specialization's arguments' namespaces too.
        if let Some(args) = self.record(entity).and_then(|r| r.arguments.clone()) {
            for a in args.iter() {
                if let Arg::Type(t) = a {
                    self.associated(*t, out);
                }
            }
        }
    }

    /// The functions a call `name(args)` may call that argument-dependent
    /// lookup finds, as seen from token `before` in `scope`: namespace-scope
    /// declarations and associated-class friends written after it are not
    /// found, except for a friend of a class whose complete-class context
    /// `scope` is in.
    pub(crate) fn adl(
        &mut self,
        name: &str,
        args: &[Typed],
        before: Option<usize>,
        scope: Option<EntityId>,
    ) -> Vec<EntityId> {
        let mut scopes = vec![];
        for (t, _) in args {
            self.associated(*t, &mut scopes);
        }
        let mut out = vec![];
        for s in scopes {
            // An associated class's friends declared or defined in it.
            if self.record(s).is_some() {
                let def = self.definition(s).unwrap_or(s);
                self.instantiate_members(def);
                for f in self.entity(def).children.clone() {
                    if self.is_hidden_friend(f)
                        && *self.entity(f).name == *name
                        && self.friend_visible(f, before, scope)
                    {
                        let f = self.friend_definition_of(f);
                        if !out.contains(&f) {
                            out.push(f);
                        }
                    }
                }
                for f in self
                    .record(def)
                    .map(|r| r.friend_declarations.clone())
                    .unwrap_or_default()
                {
                    if *self.entity(f).name == *name && self.friend_visible(f, before, scope) {
                        let f = self.friend_definition_of(f);
                        if !out.contains(&f) {
                            out.push(f);
                        }
                    }
                }
                continue;
            }
            let first = match &self.entity(s).kind {
                EntityKind::Namespace { first, .. } => *first,
                EntityKind::Unit => EntityId::UNIT,
                _ => continue,
            };
            for f in self.lookup_namespace_adl(first, name, before) {
                for f in self.follow(f) {
                    if matches!(self.entity(f).kind, EntityKind::Function(_)) && !out.contains(&f) {
                        out.push(f);
                    }
                }
            }
        }
        out
    }

    /// Whether declaration `f` is visible to lookup at token `before`:
    /// one written at or after it is not.
    fn visible_before(&self, f: EntityId, before: Option<usize>) -> bool {
        match (before, self.entity(f).at) {
            (Some(before), Some(at)) => at < before,
            _ => true,
        }
    }

    /// Whether friend `f` is visible to lookup at token `before` in
    /// `scope`: it is before the lookup, or `scope` is in the complete-class
    /// context of the class that declares it, where a later member is
    /// visible.
    fn friend_visible(&self, f: EntityId, before: Option<usize>, scope: Option<EntityId>) -> bool {
        self.visible_before(f, before) || self.in_complete_class_of(f, scope)
    }

    /// Whether `scope` lies in the complete-class context of the class that
    /// declares friend `f`: a member body, default argument, noexcept
    /// specifier or default member initializer written inside the class,
    /// where a friend declared later is visible. A class-scope alias or
    /// other member declaration is not such a context, but a member of a
    /// local class is: the local class is defined inside a function body,
    /// which is in the complete-class context of that function's class.
    fn in_complete_class_of(&self, f: EntityId, scope: Option<EntityId>) -> bool {
        let Some(class) = self.entity(f).parent else {
            return false;
        };
        let Some(def) = self.definition(class) else {
            return false;
        };
        if self.record(def).is_none() {
            return false;
        }
        let target = |e: EntityId| {
            e == class || e == def || self.record(e).is_some() && self.definition(e) == Some(def)
        };
        let mut current = scope;
        while let Some(c) = current {
            if target(c) {
                return true;
            }
            let Some(parent) = self.entity(c).parent else {
                return false;
            };
            if self.record(parent).is_some() {
                let complete = matches!(
                    &self.entity(c).kind,
                    EntityKind::Function(_) | EntityKind::Record(_)
                );
                if target(parent) {
                    return complete;
                }
                if !complete && !self.inside_function_body(parent) {
                    return false;
                }
            }
            current = Some(parent);
        }
        false
    }

    /// Whether `e` is a local class, or a class nested in one: its
    /// enclosing scopes reach a function body before a namespace or the
    /// translation unit, so its member declarations are written inside
    /// that function body.
    fn inside_function_body(&self, e: EntityId) -> bool {
        let mut current = self.entity(e).parent;
        while let Some(p) = current {
            match self.entity(p).kind {
                EntityKind::Function(_) => return true,
                EntityKind::Namespace { .. } | EntityKind::Unit => return false,
                _ => current = self.entity(p).parent,
            }
        }
        false
    }

    /// Whether a function is a friend declared or defined in its class,
    /// or made from one.
    pub(crate) fn is_hidden_friend(&self, f: EntityId) -> bool {
        let mut e = Some(f);
        while let Some(x) = e {
            if self.hidden_friends.contains(&x) {
                return true;
            }
            e = self.entity(x).pattern;
        }
        false
    }

    /// The function a call picks among candidates, and the call's type.
    pub(crate) fn call(
        &mut self,
        candidates: &[EntityId],
        explicit: Option<&[Arg]>,
        args: &[Typed],
    ) -> Result<Typed> {
        let (_, result) = self.choose(candidates, explicit, args)?;
        Ok(self.as_value(result))
    }

    /// The function overload resolution picks among candidates for
    /// arguments, and its result type.
    pub(crate) fn choose(
        &mut self,
        candidates: &[EntityId],
        explicit: Option<&[Arg]>,
        args: &[Typed],
    ) -> Result<(EntityId, TypeId)> {
        self.choose_with_env(candidates, explicit, args)
            .map(|(f, result, _)| (f, result))
    }

    /// The function overload resolution picks, its result type, and the
    /// template arguments it was chosen with.
    pub(crate) fn choose_with_env(
        &mut self,
        candidates: &[EntityId],
        explicit: Option<&[Arg]>,
        args: &[Typed],
    ) -> Result<(EntityId, TypeId, Option<Rc<Env>>)> {
        self.choose_with_nulls(candidates, explicit, args, &[])
    }

    /// Like [`choose_with_env`](Self::choose_with_env), with `nulls[i]`
    /// marking arguments that are integer zero literals (null pointer
    /// constants, convertible to any pointer or member-pointer parameter).
    pub(crate) fn choose_with_nulls(
        &mut self,
        candidates: &[EntityId],
        explicit: Option<&[Arg]>,
        args: &[Typed],
        nulls: &[bool],
    ) -> Result<(EntityId, TypeId, Option<Rc<Env>>)> {
        for (t, _) in args {
            if self.is_dependent(*t) {
                return Err(EvalError::Dependent);
            }
        }
        let mut viable: Vec<(Option<EntityId>, Vec<u8>, TypeId)> = vec![];
        let mut envs: Vec<Option<Rc<Env>>> = vec![];
        for &f in candidates {
            if let Some((ranks, result, env)) = self.viable_with_nulls(f, explicit, args, nulls) {
                viable.push((Some(f), ranks, result));
                envs.push(env);
            }
        }
        let mut best: Option<usize> = None;
        for k in 0..viable.len() {
            best = match best {
                None => Some(k),
                Some(b) if self.better(&viable[k], &viable[b]) => Some(k),
                b => b,
            };
        }
        let best = best.ok_or(EvalError::Unknown)?;
        let (f, _, result) = viable[best].clone();
        let f = f.expect("a call candidate is a function");
        Ok((f, result, envs[best].clone()))
    }

    /// The best of an operator's member candidates, called on the first
    /// argument, and its non-member ones, taking them all, ranked
    /// together: the function (none for a built-in candidate), whether
    /// it is a member, and its template arguments.
    pub(crate) fn choose_operator(
        &mut self,
        function: Operator,
        members: &[EntityId],
        others: &[EntityId],
        args: &[Typed],
    ) -> Result<(Option<EntityId>, bool, Option<Rc<Env>>)> {
        self.choose_operator_with_result(function, members, others, args)
            .map(|(f, _, member, env)| (f, member, env))
    }

    pub(crate) fn choose_operator_with_result(
        &mut self,
        function: Operator,
        members: &[EntityId],
        others: &[EntityId],
        args: &[Typed],
    ) -> Result<ChosenOperator> {
        for (t, _) in args {
            if self.is_dependent(*t) {
                return Err(EvalError::Dependent);
            }
        }
        let mut viable: Vec<(Option<EntityId>, Vec<u8>, TypeId)> = vec![];
        let mut found: Vec<(bool, Option<Rc<Env>>)> = vec![];
        for &f in members {
            if let Some((mut ranks, result, env)) = self.viable(f, None, &args[1..]) {
                // The object is the implicit object parameter, taken as
                // it is.
                ranks.insert(0, 0);
                viable.push((Some(f), ranks, result));
                found.push((true, env));
            }
        }
        for &f in others {
            if let Some((ranks, result, env)) = self.viable(f, None, args) {
                if !self.nonmember_operator_eligible(f, env.clone(), args) {
                    continue;
                }
                viable.push((Some(f), ranks, result));
                found.push((false, env));
            }
        }
        let builtins = self.builtin_operator_candidates(function, args);
        for (ranks, result) in builtins {
            viable.push((None, ranks, result));
            found.push((false, None));
        }
        let mut best: Option<usize> = None;
        for k in 0..viable.len() {
            best = match best {
                None => Some(k),
                Some(b) if self.better(&viable[k], &viable[b]) => Some(k),
                b => b,
            };
        }
        let best = best.ok_or(EvalError::Unknown)?;
        let (member, env) = found[best].clone();
        Ok((viable[best].0, viable[best].2, member, env))
    }

    /// A value of a type as a call returns it: a reference's referee, as
    /// an lvalue or xvalue.
    pub(crate) fn as_value(&mut self, t: TypeId) -> Typed {
        let c = self.canonical(t);
        match *self.ty(c) {
            Type::LValueReference(i) => (i, Category::LValue),
            Type::RValueReference(i) => {
                let ic = self.canonical(i);
                match *self.ty(ic) {
                    Type::Function { .. } => (i, Category::LValue),
                    _ => (i, Category::XValue),
                }
            }
            _ => (t, Category::PRValue),
        }
    }

    /// Whether candidate `a` is a better choice than `b`.
    fn better(
        &mut self,
        a: &(Option<EntityId>, Vec<u8>, TypeId),
        b: &(Option<EntityId>, Vec<u8>, TypeId),
    ) -> bool {
        let mut some_better = false;
        for (x, y) in a.1.iter().zip(b.1.iter()) {
            match Self::compare_ranks(*x, *y) {
                std::cmp::Ordering::Greater => return false,
                std::cmp::Ordering::Less => some_better = true,
                std::cmp::Ordering::Equal => {}
            }
        }
        if some_better {
            return true;
        }
        match (a.0, b.0) {
            (Some(fa), Some(fb)) => {
                let ta = self.parameters_of(fa).is_some();
                let tb = self.parameters_of(fb).is_some();
                match (ta, tb) {
                    (false, true) => true,
                    (true, false) => false,
                    (true, true) => {
                        let ab = self.function_more_specialized(fa, fb);
                        let ba = self.function_more_specialized(fb, fa);
                        // Of two that are alike, the more constrained one.
                        ab && !ba || ab && ba && self.more_constrained(fa, fb)
                    }
                    _ => false,
                }
            }
            // A built-in candidate is not a template, so a template
            // specialization loses to it when the conversions tie.
            (None, Some(fb)) => self.parameters_of(fb).is_some(),
            (Some(_), None) => false,
            (None, None) => false,
        }
    }

    /// Whether `b`'s parameters can be deduced from `a`'s parameter types:
    /// `a` is at least as specialized as `b`.
    fn function_more_specialized(&mut self, a: EntityId, b: EntityId) -> bool {
        let (Some(pa), Some(pb)) = (self.function_parameters(a), self.function_parameters(b))
        else {
            return false;
        };
        let ctx_a = Context::new(a, self.env_of(a));
        let ctx_b = Context::new(b, self.env_of(b));
        let params_b = self
            .parameters_of(b)
            .map(|p| p.to_vec())
            .unwrap_or_default();
        let mut bindings = HashMap::new();
        for (x, y) in pa.iter().zip(pb.iter()) {
            let tx = self.resolve_type(&x.ty, &ctx_a);
            let ty = self.resolve_type(&y.ty, &ctx_b);
            let tx = self.remove_reference(tx);
            let ty = self.remove_reference(ty);
            if !self.unify_type(ty, tx, &params_b, &mut bindings) {
                return false;
            }
        }
        true
    }

    fn function_parameters(&self, f: EntityId) -> Option<Vec<crate::syntax::Parameter>> {
        match &self.entity(f).kind {
            EntityKind::Function(func) => match &*func.ty {
                TypeName::Function(ft) => Some(ft.parameters.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a function can be called with arguments: how well each
    /// argument converts (0 exact, 1 promotion, 2 conversion, 3
    /// user-defined, 4 ellipsis), and its result type.
    pub(crate) fn viable(
        &mut self,
        f: EntityId,
        explicit: Option<&[Arg]>,
        args: &[Typed],
    ) -> Option<(Vec<u8>, TypeId, Option<Rc<Env>>)> {
        self.viable_with_nulls(f, explicit, args, &[])
    }

    pub(crate) fn viable_with_nulls(
        &mut self,
        f: EntityId,
        explicit: Option<&[Arg]>,
        args: &[Typed],
        nulls: &[bool],
    ) -> Option<(Vec<u8>, TypeId, Option<Rc<Env>>)> {
        // The candidate's types are read where it is declared: the
        // caller's requires-expression parameters and locals are not
        // in scope there, and its own parameters may share their names.
        let outer = std::mem::take(&mut self.named_types);
        let r = self.viable_inner(f, explicit, args, nulls);
        self.named_types = outer;
        r
    }

    fn viable_inner(
        &mut self,
        f: EntityId,
        explicit: Option<&[Arg]>,
        args: &[Typed],
        nulls: &[bool],
    ) -> Option<(Vec<u8>, TypeId, Option<Rc<Env>>)> {
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return None;
        };
        let TypeName::Function(ft) = &*func.ty else {
            return None;
        };
        let params = func.parameters.clone().unwrap_or_default();
        let outer = self.env_of(f);
        let mut env = outer.as_ref().map(|e| (**e).clone()).unwrap_or_default();
        if !params.is_empty() || explicit.is_some() {
            if params.is_empty() {
                return None;
            }
            let mut bindings: HashMap<EntityId, Arg> = HashMap::new();
            if let Some(explicit) = explicit {
                let mut given = Env::default();
                self.bind(&params, explicit, &mut given);
                // A pack the explicit arguments do not reach is deduced:
                // `get<0>(t)` deduces `get<size_t I, class... T>`'s `T`.
                given
                    .bindings
                    .retain(|_, a| !matches!(a, Arg::Pack(items) if items.is_empty()));
                bindings.extend(given.bindings);
            }
            // Deduce the rest from the arguments.
            let mut deduce_env = env.clone();
            deduce_env.bindings.extend(bindings.clone());
            let ctx0 = Context::new(f, Some(Rc::new(deduce_env)));
            for (i, p) in ft.parameters.iter().enumerate() {
                if let TypeName::Pack(inner) = &p.ty {
                    // Packs the explicit arguments gave already have their
                    // elements: `f<bool, int>(5, 4)` converts 5 to bool.
                    let named = self.packs_of_type(inner, &ctx0);
                    if !named.is_empty() && named.iter().all(|(q, _)| bindings.contains_key(q)) {
                        break;
                    }
                    let pattern = self.resolve_type(inner, &ctx0);
                    let mut items: HashMap<EntityId, Vec<Arg>> = HashMap::new();
                    for a in args.get(i..).unwrap_or(&[]) {
                        let mut one = bindings.clone();
                        let packs: Vec<EntityId> = params
                            .iter()
                            .copied()
                            .filter(|q| !bindings.contains_key(q))
                            .collect();
                        if !self.deduce_argument(pattern, *a, &params, &mut one) {
                            return None;
                        }
                        for q in packs {
                            if let Some(v) = one.get(&q) {
                                items.entry(q).or_default().push(v.clone());
                            }
                        }
                    }
                    for (q, list) in items {
                        bindings.insert(q, Arg::Pack(Rc::from(list)));
                    }
                    break;
                }
                let Some(a) = args.get(i) else { break };
                let pt = self.resolve_type(&p.ty, &ctx0);
                if self.is_dependent(pt) && !self.deduce_argument(pt, *a, &params, &mut bindings) {
                    return None;
                }
            }
            // Defaults, and empty packs.
            for p in &params {
                if bindings.contains_key(p) {
                    continue;
                }
                let EntityKind::TemplateParameter(tp) = self.entity(*p).kind.clone() else {
                    return None;
                };
                if tp.pack {
                    bindings.insert(*p, Arg::Pack(Rc::from(Vec::<Arg>::new())));
                    continue;
                }
                let mut e = env.clone();
                e.bindings.extend(bindings.clone());
                let dctx = Context::new(f, Some(Rc::new(e)));
                let value = if let Some(t) = &tp.default_type {
                    let t = self.resolve_type(t, &dctx);
                    Arg::Type(t)
                } else if let Some(v) = &tp.default_value {
                    match self.evaluate(v.clone(), &dctx) {
                        Ok(v) => Arg::Value(v),
                        Err(_) => return None,
                    }
                } else {
                    return None;
                };
                bindings.insert(*p, value);
            }
            env.bindings.extend(bindings);
        }
        let ctx = Context::new(f, Some(Rc::new(env)));
        // Substitution must not fail: `enable_if_t<false, int> = 0`.
        for p in &params {
            let EntityKind::TemplateParameter(tp) = self.entity(*p).kind.clone() else {
                continue;
            };
            let failed = match (&tp.ty, &tp.default_type) {
                (Some(t), _) if tp.kind == ParameterKind::Value => {
                    let t = self.resolve_type(t, &ctx);
                    self.type_failed(t)
                }
                (_, Some(_)) => match ctx.env.as_ref().and_then(|e| e.get(*p)).cloned() {
                    Some(a) => self.arg_failed(&a),
                    None => false,
                },
                _ => false,
            };
            if failed {
                return None;
            }
        }
        // Its `requires` clause must hold for the arguments deduced.
        if let Some(env) = ctx.env.clone()
            && !self.constraint_satisfied(f, &env)
        {
            return None;
        }
        // The parameters' types, a pack's for each of its elements.
        let mut types: Vec<(TypeId, bool)> = vec![];
        for p in &ft.parameters {
            if let TypeName::Pack(inner) = &p.ty {
                for t in self.pack_element_types(inner, &ctx) {
                    types.push((t, false));
                }
                continue;
            }
            let t = self.resolve_type(&p.ty, &ctx);
            types.push((t, p.default.is_some()));
        }
        if args.len() > types.len() && !ft.variadic {
            return None;
        }
        if types[args.len().min(types.len())..].iter().any(|(_, d)| !d) {
            return None;
        }
        let mut ranks = vec![];
        for (i, a) in args.iter().enumerate() {
            match types.get(i) {
                Some((t, _)) => {
                    if self.type_failed(*t) {
                        return None;
                    }
                    let rank = self.rank(*t, *a).or_else(|| {
                        if nulls.get(i).copied().unwrap_or(false) {
                            let np = self.builtin(Builtin::NullPtr);
                            // An integer literal `0` converting to a pointer,
                            // member pointer, or `std::nullptr_t` is always at
                            // least a conversion (rank 2 -> 8), never an exact
                            // match as a true `nullptr` prvalue is.
                            self.rank(*t, (np, Category::PRValue))
                                .map(|r| if r < 8 { r + 8 } else { r })
                        } else {
                            None
                        }
                    })?;
                    ranks.push(rank);
                }
                // A braced list cannot be passed to an ellipsis.
                None if matches!(self.ty(a.0), Type::InitList(_)) => return None,
                None => ranks.push(Self::ELLIPSIS),
            }
        }
        // A constructor's or destructor's call gives no value.
        let result = if matches!(
            func.kind,
            FunctionKind::Constructor | FunctionKind::Destructor
        ) {
            self.intern(Type::Builtin(Builtin::Void))
        } else {
            self.result_type(f, &ft.result, &ctx)
        };
        if self.type_failed(result) && result != self.pending_result() {
            return None;
        }
        Some((ranks, result, ctx.env.clone()))
    }

    /// The types a function parameter pack's pattern `inner` gives, one for
    /// each element of the packs it names, as `ctx` binds them.
    pub(crate) fn pack_element_types(&mut self, inner: &TypeName, ctx: &Context) -> Vec<TypeId> {
        let packs = self.packs_of_type(inner, ctx);
        let n = packs.first().map(|(_, n)| *n).unwrap_or(0);
        let mut out = vec![];
        for k in 0..n {
            let mut e = ctx.env.as_ref().map(|e| (**e).clone()).unwrap_or_default();
            for (q, _) in &packs {
                if let Some(Arg::Pack(items)) = ctx.env.as_ref().and_then(|e| e.get(*q)).cloned()
                    && let Some(item) = items.get(k)
                {
                    e.bindings.insert(*q, item.clone());
                }
            }
            out.push(self.resolve_type(inner, &Context::new(ctx.scope, Some(Rc::new(e)))));
        }
        out
    }

    /// The pack parameters a type names, with their lengths.
    fn packs_of_type(&mut self, t: &TypeName, ctx: &Context) -> Vec<(EntityId, usize)> {
        let arg = TemplateArgument::Type(t.clone());
        self.packs_in_argument(&arg, ctx)
    }

    /// Deduces template parameters from one argument for a parameter of
    /// type `p`.
    fn deduce_argument(
        &mut self,
        p: TypeId,
        a: Typed,
        params: &[EntityId],
        b: &mut HashMap<EntityId, Arg>,
    ) -> bool {
        let (at, category) = a;
        if let Type::InitList(items) = self.ty(at).clone() {
            return self.deduce_list(p, &items, params, b);
        }
        // A function's name deduces nothing: its parameter is deduced from
        // the other arguments, and then chooses the function.
        if let Type::Overloaded(_) = self.ty(at) {
            return true;
        }
        let pc = match *self.ty(p) {
            Type::Elaborated { named, .. } => named,
            _ => p,
        };
        // A forwarding reference takes an lvalue as a reference.
        if let Type::RValueReference(inner) = *self.ty(pc)
            && let Type::Parameter(e) = *self.ty(inner)
            && params.contains(&e)
        {
            let given = if category == Category::LValue {
                self.intern(Type::LValueReference(at))
            } else {
                at
            };
            return self.unify_type(inner, given, params, b);
        }
        let (pattern, given) = match *self.ty(pc) {
            // The referee may be more qualified than the argument: `const
            // T&` takes a `T` lvalue.
            Type::LValueReference(i) | Type::RValueReference(i) => match *self.ty(i) {
                Type::Qualified {
                    inner,
                    constant,
                    volatile,
                } => {
                    let ac = self.canonical(at);
                    let (bare, cc, cv) = match *self.ty(ac) {
                        Type::Qualified {
                            inner,
                            constant,
                            volatile,
                        } => (inner, constant, volatile),
                        _ => (ac, false, false),
                    };
                    let rest = self.qualify(bare, cc && !constant, cv && !volatile);
                    (inner, rest)
                }
                _ => (i, at),
            },
            _ => {
                let d = self.decay(at);
                let pattern = match *self.ty(pc) {
                    Type::Qualified { inner, .. } => inner,
                    _ => pc,
                };
                (pattern, d)
            }
        };
        // A parameter whose type has the parameters only in non-deduced
        // contexts (`FormatSpec<Args...>`, an alias of
        // `Spec<ArgumentToConv<Args>()...>`) deduces nothing; the argument
        // converts to it once the others have deduced them.
        if !self.deducible_in(pattern, params) {
            return true;
        }
        let saved = b.clone();
        if self.unify_type(pattern, given, params, b) {
            return true;
        }
        *b = saved.clone();
        // What a pointer parameter points at may be more qualified than
        // what the argument points at: `const U*` takes a `char*`.
        if let Some((p2, g2)) = self.pointee_qualified(pattern, given) {
            if self.unify_type(p2, g2, params, b) {
                return true;
            }
            *b = saved;
        }
        // A class derived from the specialization a parameter names.
        if let Some(r) = self.record_of(given) {
            let bases = self.bases(self.definition(r).unwrap_or(r));
            for base in bases.iter() {
                let mut trial = b.clone();
                if self.deduce_argument(pattern, (*base, category), params, &mut trial) {
                    *b = trial;
                    return true;
                }
            }
        }
        // A pointer to a class derived from the specialization a pointer
        // parameter points at.
        let gc = self.canonical(given);
        if let Type::Pointer(_) = *self.ty(pattern)
            && let Type::Pointer(gp) = *self.ty(gc)
        {
            let gp = self.canonical(gp);
            let (bare, constant, volatile) = match *self.ty(gp) {
                Type::Qualified {
                    inner,
                    constant,
                    volatile,
                } => (inner, constant, volatile),
                _ => (gp, false, false),
            };
            if let Some(r) = self.record_of(bare) {
                let bases = self.bases(self.definition(r).unwrap_or(r));
                for base in bases.iter() {
                    let q = self.qualify(*base, constant, volatile);
                    let pointer = self.intern(Type::Pointer(q));
                    let mut trial = b.clone();
                    if self.deduce_argument(
                        pattern,
                        (pointer, Category::PRValue),
                        params,
                        &mut trial,
                    ) {
                        *b = trial;
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Whether any of `params` is in a deduced context of the type `p`:
    /// the type itself, what it is built from, or a template argument
    /// naming one; not an expression built from one.
    fn deducible_in(&mut self, p: TypeId, params: &[EntityId]) -> bool {
        match self.ty(p).clone() {
            Type::Parameter(e) => params.contains(&e),
            Type::Elaborated { named: t, .. }
            | Type::Qualified { inner: t, .. }
            | Type::Pointer(t)
            | Type::LValueReference(t)
            | Type::RValueReference(t)
            | Type::IncompleteArray(t)
            | Type::ConstantArray { element: t, .. }
            | Type::Atomic(t)
            | Type::Vector { element: t, .. }
            | Type::Typedef { underlying: t, .. }
            | Type::Substituted { replacement: t, .. } => self.deducible_in(t, params),
            Type::DependentArray { element, size } => {
                size.len() == 1
                    && params
                        .iter()
                        .any(|e| self.entity(*e).name == self.tokens[size.start].text)
                    || self.deducible_in(element, params)
            }
            Type::MemberPointer { class, pointee } => {
                self.deducible_in(class, params) || self.deducible_in(pointee, params)
            }
            Type::Function {
                result, parameters, ..
            } => {
                self.deducible_in(result, params)
                    || parameters.iter().any(|t| self.deducible_in(*t, params))
            }
            Type::Specialization {
                template,
                arguments,
                ..
            } => {
                if params.contains(&template) {
                    return true;
                }
                let EntityKind::Alias(alias) = self.entity(template).kind.clone() else {
                    return arguments.iter().any(|a| self.deducible_arg(a, params));
                };
                let Some(own) = alias.parameters else {
                    return true;
                };
                // An alias template: the arguments for its parameters that
                // its type has in deduced contexts.
                let ctx = Context::new(template, self.env_of(template));
                let aliased = self.resolve_type(&alias.ty, &ctx);
                own.iter().enumerate().any(|(k, o)| {
                    arguments
                        .get(k)
                        .is_some_and(|a| self.deducible_arg(a, params))
                        && self.deducible_in(aliased, &[*o])
                })
            }
            // `typename T::type` and `decltype(e)` are not deduced from.
            Type::DependentName { .. } | Type::Decltype(_) => false,
            // Not worked out: left to deduction to tell.
            Type::Unknown(_) => true,
            Type::Builtin(_)
            | Type::Record(_)
            | Type::Enum(_)
            | Type::InitList(_)
            | Type::Overloaded(_) => false,
        }
    }

    /// Whether any of `params` is in a deduced context of the template
    /// argument `a`.
    fn deducible_arg(&mut self, a: &Arg, params: &[EntityId]) -> bool {
        match a {
            Arg::Type(t) => self.deducible_in(*t, params),
            Arg::Template(e) => params.contains(e),
            Arg::Pack(items) => items.iter().any(|i| self.deducible_arg(i, params)),
            Arg::Dependent(tokens, _) => {
                tokens.len() == 1
                    && params
                        .iter()
                        .any(|e| self.entity(*e).name == self.tokens[tokens.start].text)
            }
            Arg::Value(_) | Arg::Written(..) => false,
        }
    }

    /// Deduces template parameters from a braced list's items, of types
    /// `items`, for a parameter of type `p`: an array's element type and
    /// bound, or `std::initializer_list`'s element type. Any other
    /// parameter is not deduced from a braced list.
    fn deduce_list(
        &mut self,
        p: TypeId,
        items: &[Typed],
        params: &[EntityId],
        b: &mut HashMap<EntityId, Arg>,
    ) -> bool {
        let t = self.list_target(p);
        let element = match self.ty(t).clone() {
            Type::DependentArray { element, size } => {
                if size.len() == 1 {
                    let name = self.tokens[size.start].text.clone();
                    if let Some(e) = params
                        .iter()
                        .copied()
                        .find(|e| self.entity(*e).name == name)
                    {
                        let size_t = self.intern(Type::Builtin(Builtin::UnsignedLong));
                        let n = Arg::Value(super::Value::Integer(items.len() as i128, size_t));
                        if b.get(&e).is_some_and(|v| *v != n) {
                            return false;
                        }
                        b.insert(e, n);
                    }
                }
                element
            }
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => element,
            _ => match self.initializer_list_element(t) {
                Some(element) => element,
                None => return true,
            },
        };
        if !self.is_dependent(element) {
            return true;
        }
        items
            .iter()
            .all(|i| self.deduce_argument(element, *i, params, b))
    }

    /// The type a parameter of type `p` gives an object of when a braced
    /// list initializes it: what a reference refers to, unqualified.
    fn list_target(&mut self, p: TypeId) -> TypeId {
        let mut t = p;
        loop {
            match *self.ty(t) {
                Type::Elaborated { named, .. } => t = named,
                Type::LValueReference(i) | Type::RValueReference(i) => t = i,
                Type::Qualified { inner, .. } => t = inner,
                Type::Typedef { underlying, .. } => t = underlying,
                _ => return t,
            }
        }
    }

    /// `E` when `t` is `std::initializer_list<E>`, as written.
    pub(crate) fn initializer_list_element(&mut self, t: TypeId) -> Option<TypeId> {
        let template = match *self.ty(t) {
            Type::Specialization { template, .. } => template,
            Type::Record(r) => self.record(r)?.template?,
            _ => return None,
        };
        if &*self.entity(template).name != "initializer_list"
            || self.qualified_spelling(template) != "std::initializer_list"
        {
            return None;
        }
        let arguments = match self.ty(t).clone() {
            Type::Specialization { arguments, .. } => arguments,
            Type::Record(r) => self.record(r)?.arguments.clone()?,
            _ => return None,
        };
        match arguments.first() {
            Some(Arg::Type(e)) => Some(*e),
            _ => None,
        }
    }

    /// For a pattern `const U*` and an argument `char*` (or `const
    /// char*`): the pattern and argument with the pattern's qualifiers on
    /// what they point at taken off both, `U*` and `char*`.
    fn pointee_qualified(&mut self, pattern: TypeId, given: TypeId) -> Option<(TypeId, TypeId)> {
        let Type::Pointer(pp) = *self.ty(pattern) else {
            return None;
        };
        let Type::Qualified {
            inner,
            constant,
            volatile,
        } = *self.ty(pp)
        else {
            return None;
        };
        let gc = self.canonical(given);
        let Type::Pointer(gp) = *self.ty(gc) else {
            return None;
        };
        let gc = self.canonical(gp);
        let (bare, cc, cv) = match *self.ty(gc) {
            Type::Qualified {
                inner,
                constant,
                volatile,
            } => (inner, constant, volatile),
            _ => (gc, false, false),
        };
        let rest = self.qualify(bare, cc && !constant, cv && !volatile);
        let p2 = self.intern(Type::Pointer(inner));
        let g2 = self.intern(Type::Pointer(rest));
        Some((p2, g2))
    }

    /// How an argument converts to a parameter's type, lower better; none
    /// when it cannot. The category is the rank over four (exact,
    /// promotion, conversion, user-defined, ellipsis) and the rest says
    /// how a reference binding or pointer conversion qualifies: see
    /// [`qualification`](Self::qualification).
    pub(crate) fn rank(&mut self, p: TypeId, a: Typed) -> Option<u8> {
        // A function's name, for a pointer or reference to a function of
        // its type: an exact match.
        if let Type::Overloaded(candidates) = self.ty(a.0).clone() {
            return self.resolve_overloaded(&candidates, None, p).map(|_| 0);
        }
        if let Type::InitList(items) = self.ty(a.0).clone() {
            let r = self.list_rank(p, &items)?;
            let target = self.list_target(p);
            let to_list = self.initializer_list_element(target).is_some() || {
                let c = self.canonical(target);
                self.initializer_list_element(c).is_some()
            };
            return Some(if to_list {
                r
            } else {
                r | Self::NOT_TO_INITIALIZER_LIST
            });
        }
        let user = self.converting == 0;
        let r = self.rank_with(p, a, user)?;
        Some(r * 4 + self.qualification(p, a.0))
    }

    /// Marks the rank of a braced list that initializes something other
    /// than an `std::initializer_list`: one that initializes one is
    /// better, whatever its elements' conversions ([over.ics.rank]/3.1).
    pub(crate) const NOT_TO_INITIALIZER_LIST: u8 = 128;

    /// How a braced list of `items` initializes a parameter of type `p`,
    /// ranked as [`rank`](Self::rank) ranks. One item of a type that is
    /// not a class or an aggregate, or of the class itself, converts as
    /// the item does, a reference binding to it. Otherwise the list
    /// initializes an object: as its worst item converts to an array's or
    /// `initializer_list`'s elements, through an initializer-list
    /// constructor or another, as an aggregate's members.
    fn list_rank(&mut self, p: TypeId, items: &[Typed]) -> Option<u8> {
        let target = self.list_target(p);
        let tc = self.canonical(target);
        let tc = self.unqualified(tc);
        let to_list = self.initializer_list_element(target).is_some()
            || self.initializer_list_element(tc).is_some();
        let pc = self.canonical(p);
        let reference = matches!(
            self.ty(pc),
            Type::LValueReference(_) | Type::RValueReference(_)
        );
        if let [one] = items
            && !matches!(self.ty(one.0), Type::InitList(_))
            && !to_list
        {
            let class = self.record_of(tc).is_some();
            let array = matches!(
                self.ty(tc),
                Type::ConstantArray { .. } | Type::IncompleteArray(_)
            );
            let own = {
                let oc = self.canonical(one.0);
                let oc = self.remove_reference(oc);
                let oc = self.canonical(oc);
                self.unqualified(oc) == tc
            };
            // A class that is not an aggregate, taken by value, is
            // initialized by an initializer-list constructor that takes
            // the list before it is copied from its own type.
            let by_list_constructor =
                class && own && !reference && self.list_constructor_rank(tc, items).is_some();
            if !class && !array || class && own && !by_list_constructor {
                match self.rank(p, *one) {
                    Some(r) => return Some(r),
                    // A reference the item cannot bind takes a temporary
                    // made from it.
                    None if reference && !class => {}
                    None => return None,
                }
            }
        }
        // A reference binds to the object the list initializes: not an
        // lvalue reference unless to `const`.
        if let Type::LValueReference(i) = *self.ty(pc) {
            let ic = self.canonical(i);
            let (constant, volatile, _) = self.qualifiers(ic);
            if !constant || volatile {
                return None;
            }
        }
        let worst = |this: &mut Self, element: TypeId| -> Option<u8> {
            let mut worst = 0;
            for i in items {
                let r = this.rank(element, *i)? & !Self::NOT_TO_INITIALIZER_LIST;
                worst = worst.max(r / 4);
            }
            Some(worst * 4)
        };
        if let Some(element) = self.initializer_list_element(target) {
            return worst(self, element);
        }
        if let Some(element) = self.initializer_list_element(tc) {
            return worst(self, element);
        }
        match self.ty(tc).clone() {
            Type::ConstantArray { element, size } => {
                if items.len() as u64 > size {
                    return None;
                }
                worst(self, element)
            }
            Type::IncompleteArray(element) => worst(self, element),
            Type::Record(r) => {
                let def = self.definition(r)?;
                let constructors = self.declared_constructors(def);
                if constructors.is_empty() {
                    // An aggregate's bases and members, in order.
                    let fields = self
                        .entity(def)
                        .children
                        .iter()
                        .filter(|c| matches!(self.entity(**c).kind, EntityKind::Field(_)))
                        .count();
                    let bases = self.bases(def).len();
                    return (items.len() <= fields + bases).then_some(12);
                }
                // Initializer-list constructors first, taking the list.
                if let Some(r) = self.list_constructor_rank(tc, items) {
                    return Some(r);
                }
                if self.converting > 0 {
                    return None;
                }
                self.converting += 1;
                let chosen = self.choose(&constructors, None, items);
                self.converting -= 1;
                match chosen {
                    Ok((f, _)) if !self.deleted(f) => Some(12),
                    _ => None,
                }
            }
            _ => match items {
                [] => Some(0),
                // A temporary for a reference the item cannot bind.
                [one] => Some(self.rank(tc, *one)? & !3),
                _ => None,
            },
        }
    }

    /// The rank of the list `items` converting to class `tc` by one of
    /// its initializer-list constructors, if one takes it.
    fn list_constructor_rank(&mut self, tc: TypeId, items: &[Typed]) -> Option<u8> {
        let Type::Record(r) = *self.ty(tc) else {
            return None;
        };
        let def = self.definition(r)?;
        let list_constructors: Vec<EntityId> = self
            .declared_constructors(def)
            .into_iter()
            .filter(|c| self.is_initializer_list_constructor(*c))
            .collect();
        if list_constructors.is_empty() {
            return None;
        }
        let list = self.intern(Type::InitList(Rc::from(items.to_vec())));
        match self.choose(&list_constructors, None, &[(list, Category::PRValue)]) {
            Ok((f, _)) if !self.deleted(f) => Some(12),
            _ => None,
        }
    }

    /// Whether constructor `c` is an initializer-list constructor: its
    /// first parameter is `std::initializer_list<E>`, or a reference to
    /// one, and any others have defaults.
    pub(crate) fn is_initializer_list_constructor(&mut self, c: EntityId) -> bool {
        let EntityKind::Function(f) = self.entity(c).kind.clone() else {
            return false;
        };
        let TypeName::Function(ft) = &*f.ty else {
            return false;
        };
        let Some((first, rest)) = ft.parameters.split_first() else {
            return false;
        };
        if rest.iter().any(|p| p.default.is_none()) {
            return false;
        }
        let ctx = Context::new(c, self.env_of(c));
        let t = self.resolve_type(&first.ty, &ctx);
        let t = self.list_target(t);
        let tc = self.canonical(t);
        let tc = self.unqualified(tc);
        self.initializer_list_element(t).is_some() || self.initializer_list_element(tc).is_some()
    }

    /// The rank of an argument passed to an ellipsis: worse than any
    /// other conversion, a braced list's included.
    pub(crate) const ELLIPSIS: u8 = 16 | Self::NOT_TO_INITIALIZER_LIST;

    /// Whether argument rank `x` is better (less) or worse than `y`. Two
    /// of a category are told apart by qualification only where both
    /// bind a reference or convert a pointer: of those, the one adding
    /// no `const` or `volatile` is better.
    pub(crate) fn compare_ranks(x: u8, y: u8) -> std::cmp::Ordering {
        let list = Self::NOT_TO_INITIALIZER_LIST;
        if x & list != y & list {
            return (x & list).cmp(&(y & list));
        }
        let (x, y) = (x & !list, y & !list);
        let by_category = (x / 4).cmp(&(y / 4));
        if by_category.is_ne() || x.is_multiple_of(4) || y.is_multiple_of(4) {
            return by_category;
        }
        (x % 4).cmp(&(y % 4))
    }

    /// 0 when parameter `p` neither is a reference nor converts a pointer
    /// argument of type `a`; otherwise 1, or 2 when the binding or
    /// conversion adds `const` or `volatile` to what is referred to or
    /// pointed at.
    fn qualification(&mut self, p: TypeId, a: TypeId) -> u8 {
        let pc = self.canonical(p);
        let ac = self.canonical(a);
        let (target, given) = match (self.ty(pc).clone(), self.ty(ac).clone()) {
            (Type::LValueReference(r) | Type::RValueReference(r), _) => (r, ac),
            (Type::Pointer(x), Type::Pointer(y)) => (x, y),
            // An array decays to a pointer to its elements.
            (
                Type::Pointer(x),
                Type::ConstantArray { element, .. } | Type::IncompleteArray(element),
            ) => (x, element),
            _ => return 0,
        };
        let t = self.canonical(target);
        let g = self.canonical(given);
        // An array is as qualified as its elements: a row of a
        // `const char[2][4]` is const.
        let (tc, tv) = self.object_qualifiers(t);
        let (gc, gv) = self.object_qualifiers(g);
        if (tc && !gc) || (tv && !gv) { 2 } else { 1 }
    }

    /// [`rank`](Self::rank), with a user-defined conversion allowed or
    /// not: a converting constructor's parameter takes its argument by
    /// standard conversions only.
    fn rank_with(&mut self, p: TypeId, a: Typed, user: bool) -> Option<u8> {
        let (at, category) = a;
        let pc = self.canonical(p);
        let (referee, reference) = match *self.ty(pc) {
            Type::LValueReference(i) => (i, Some(true)),
            Type::RValueReference(i) => (i, Some(false)),
            _ => (pc, None),
        };
        let referee_const = matches!(self.ty(referee), Type::Qualified { constant: true, .. });
        match reference {
            Some(true) if !referee_const && category != Category::LValue => return None,
            Some(false) if category == Category::LValue => return None,
            _ => {}
        }
        let pu = self.unqualified(referee);
        let ac = self.canonical(at);
        let au = self.unqualified(ac);
        // A reference binds directly to an object of its type, or of a
        // class derived from it, only as qualified as it is or more:
        // `M&` not to a `const M`. A scalar prvalue has no qualifiers to
        // keep; another type may still convert, by a conversion function
        // whose result is then what binds.
        let direct = pu == au
            || match (self.record_of(pu), self.record_of(au)) {
                (Some(base), Some(derived)) => self.derives_from(derived, base),
                _ => false,
            };
        // Nor does a non-const lvalue reference bind to the temporary a
        // built-in conversion makes: only a class's conversion function
        // can give it an lvalue of another type.
        if reference == Some(true) && !referee_const && !direct && self.record_of(au).is_none() {
            return None;
        }
        if reference.is_some()
            && direct
            && (category != Category::PRValue || self.record_of(au).is_some())
        {
            let (a_const, a_volatile) = self.object_qualifiers(ac);
            let (r_const, r_volatile) = self.object_qualifiers(referee);
            if a_const && !r_const || a_volatile && !r_volatile {
                return None;
            }
        }
        if pu == au {
            return Some(0);
        }
        let pt = self.ty(pu).clone();
        let atype = self.ty(au).clone();
        match (&pt, &atype) {
            (Type::Builtin(x), Type::Builtin(y)) if *x != Builtin::Void && *y != Builtin::Void => {
                if *y == Builtin::NullPtr {
                    return (*x == Builtin::Bool).then_some(2);
                }
                if *x == Builtin::NullPtr {
                    return None;
                }
                let promoted = self.promote(au);
                if promoted == pu {
                    return Some(1);
                }
                if *y == Builtin::Float && *x == Builtin::Double {
                    return Some(1);
                }
                Some(2)
            }
            (Type::Builtin(x), Type::Enum(_)) if x.is_integer() => {
                let promoted = self.promote(au);
                Some(if promoted == pu { 1 } else { 2 })
            }
            (Type::Builtin(Builtin::Bool), Type::Pointer(_) | Type::MemberPointer { .. }) => {
                Some(2)
            }
            (Type::Pointer(_) | Type::MemberPointer { .. }, Type::Builtin(Builtin::NullPtr)) => {
                Some(2)
            }
            (Type::Pointer(x), Type::Pointer(y)) => {
                let xc = self.canonical(*x);
                let yc = self.canonical(*y);
                let xu = self.unqualified(xc);
                let yu = self.unqualified(yc);
                // The same pointee type, or one gaining qualifiers
                // (`char **` to `const char *const *`), never one losing
                // them (`const int *` does not convert to `int *`).
                if self.qualifies(*x, *y, true) {
                    return Some(0);
                }
                if matches!(self.ty(xu), Type::Builtin(Builtin::Void)) {
                    return Some(2);
                }
                // A base keeps the qualifiers what it is part of has.
                let (xc_const, xc_volatile, _) = self.qualifiers(xc);
                let (yc_const, yc_volatile, _) = self.qualifiers(yc);
                if yc_const && !xc_const || yc_volatile && !xc_volatile {
                    return None;
                }
                match (self.record_of(xu), self.record_of(yu)) {
                    (Some(base), Some(derived)) if self.derives_from(derived, base) => Some(2),
                    _ => None,
                }
            }
            (
                Type::Pointer(x),
                Type::ConstantArray { element, .. } | Type::IncompleteArray(element),
            ) => {
                let xc = self.canonical(*x);
                let xu = self.unqualified(xc);
                let ec = self.canonical(*element);
                let eu = self.unqualified(ec);
                // The pointer keeps every qualifier of the elements.
                let (xc_, xv) = self.object_qualifiers(xc);
                let (ec_, ev) = self.object_qualifiers(ec);
                if (ec_ && !xc_) || (ev && !xv) {
                    return None;
                }
                if xu == eu || self.qualifies(*x, *element, true) {
                    return Some(0);
                }
                // An array decays to a pointer, which converts to `void *`.
                matches!(self.ty(xu), Type::Builtin(Builtin::Void)).then_some(2)
            }
            (Type::Pointer(x), Type::Function { .. }) => {
                let xc = self.canonical(*x);
                (xc == au).then_some(0)
            }
            (Type::Record(_), Type::Record(_)) => match (self.record_of(pu), self.record_of(au)) {
                (Some(base), Some(derived)) if self.derives_from(derived, base) => Some(2),
                _ if user && self.user_converts(pu, a) => Some(3),
                _ => None,
            },
            (Type::Record(_), _) | (_, Type::Record(_)) if user && self.user_converts(pu, a) => {
                Some(3)
            }
            (Type::Record(_), _) | (_, Type::Record(_)) => None,
            (Type::Enum(_), _) => None,
            _ => None,
        }
    }
}

impl Sema {
    /// The `const` and `volatile` on a canonical type, and the type
    /// without them.
    /// Whether an object of type `t` is `const` and `volatile`: an
    /// array is as its elements are.
    fn object_qualifiers(&mut self, t: TypeId) -> (bool, bool) {
        let (c, v, inner) = self.qualifiers(t);
        match *self.ty(inner) {
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                let (ec, ev) = self.object_qualifiers(element);
                (c || ec, v || ev)
            }
            _ => (c, v),
        }
    }

    pub(crate) fn qualifiers(&mut self, t: TypeId) -> (bool, bool, TypeId) {
        let c = self.canonical(t);
        match *self.ty(c) {
            Type::Qualified {
                inner,
                constant,
                volatile,
            } => (constant, volatile, self.canonical(inner)),
            _ => (false, false, c),
        }
    }

    /// Whether what a pointer to `from` points at converts to what one to
    /// `to` points at by a qualification conversion: the same types at
    /// every level, no qualifier taken away, and `const` at every level
    /// above one that gains a qualifier (`all_const`, for the levels
    /// passed).
    pub(super) fn qualifies(&mut self, to: TypeId, from: TypeId, all_const: bool) -> bool {
        let (tc, tv, tu) = self.qualifiers(to);
        let (fc, fv, fu) = self.qualifiers(from);
        if (fc && !tc) || (fv && !tv) {
            return false;
        }
        if (tc != fc || tv != fv) && !all_const {
            return false;
        }
        if tu == fu {
            return true;
        }
        match (self.ty(tu).clone(), self.ty(fu).clone()) {
            (Type::Pointer(t), Type::Pointer(f)) => self.qualifies(t, f, all_const && tc),
            // An array's qualifiers are its elements': the same level.
            (Type::IncompleteArray(t), Type::IncompleteArray(f)) => self.qualifies(t, f, all_const),
            (
                Type::ConstantArray {
                    element: t,
                    size: n,
                },
                Type::ConstantArray {
                    element: f,
                    size: m,
                },
            ) if n == m => self.qualifies(t, f, all_const),
            _ => false,
        }
    }

    /// Whether an argument converts to class or other type `to` by one
    /// user-defined conversion: a converting constructor of `to` taking
    /// it by standard conversions, or a conversion function of its class.
    fn user_converts(&mut self, to: TypeId, a: Typed) -> bool {
        let ac = self.canonical(a.0);
        let au = self.unqualified(ac);
        if let Some(r) = self.record_of(to)
            && let Some(def) = self.definition(r)
        {
            self.instantiate_members(def);
            // Its own constructors, and those it inherits but those
            // taking an object of a base, which are no conversion.
            let mut constructors = self.entity(def).children.clone();
            for (f, _) in self.inherited_constructors(def) {
                if !self.inherited_copies(f, def) {
                    constructors.push(f);
                }
            }
            for c in constructors {
                let EntityKind::Function(f) = self.entity(c).kind.clone() else {
                    continue;
                };
                if f.kind != FunctionKind::Constructor || self.is_explicit(c) {
                    continue;
                }
                let TypeName::Function(ft) = &*f.ty else {
                    continue;
                };
                let required = ft.parameters.iter().filter(|p| p.default.is_none()).count();
                if ft.parameters.is_empty() || required > 1 {
                    continue;
                }
                // A template's parameters are deduced from the argument,
                // and substitution must not fail.
                if f.parameters.is_some() {
                    self.converting += 1;
                    let viable = self.viable(c, None, &[a]).is_some();
                    self.converting -= 1;
                    if viable {
                        return true;
                    }
                    continue;
                }
                let ctx = self.context_of(c);
                let pt = self.resolve_type(&ft.parameters[0].ty, &ctx);
                if self.rank_with(pt, a, false).is_some() {
                    return true;
                }
            }
        }
        self.record_of(au).is_some() && self.converts_by_function(ac, a.1, to)
    }
}

impl Typer<'_> {
    fn sema(&mut self) -> &mut Sema {
        self.ev.sema
    }

    /// Types another expression's tokens where this one is read, with
    /// template parameters given other values.
    fn sub(&mut self, tokens: Tokens, ctx: &Context) -> Result<Typed> {
        self.ev.sema.expression_type(tokens, ctx)
    }

    pub fn expression(&mut self) -> Result<Typed> {
        let mut v = self.assignment()?;
        while self.ev.at(",") {
            let at = self.ev.pos;
            self.ev.pos += 1;
            let right = self.assignment()?;
            v = self.comma(v, right, at)?;
        }
        Ok(v)
    }

    /// The type of `a, b`: an overloaded `operator,` when one applies,
    /// otherwise `b`.
    fn comma(&mut self, a: Typed, b: Typed, at: usize) -> Result<Typed> {
        let s = self.sema();
        if s.is_dependent(a.0) || s.is_dependent(b.0) {
            return Err(EvalError::Dependent);
        }
        let ac = s.canonical(a.0);
        let au = s.unqualified(ac);
        let bc = s.canonical(b.0);
        let bu = s.unqualified(bc);
        let user_defined = |s: &Sema, t: TypeId| matches!(s.ty(t), Type::Record(_) | Type::Enum(_));
        if (user_defined(s, au) || user_defined(s, bu))
            && let Ok(v) = self.overloaded(Operator::Comma, &[a, b], at)
        {
            return Ok(v);
        }
        Ok(b)
    }

    fn assignment(&mut self) -> Result<Typed> {
        let left = self.conditional()?;
        if let Some(op) = AssignOperator::from_token(self.ev.text(0)) {
            let at = self.ev.pos;
            self.ev.pos += 1;
            let right = self.assignment()?;
            return self.assigned(op, left, right, at);
        }
        Ok(left)
    }

    /// The type of `left op right` for an assignment. With an operand of
    /// class or enumeration type, the overloaded operator a call picks:
    /// for `=` only a member of the left operand's class, for a compound
    /// assignment members and non-members alike. Otherwise the built-in
    /// operator's, the object assigned to; an error when no built-in one
    /// takes the operands, as a class with no operator and nothing to
    /// convert to gives none.
    fn assigned(
        &mut self,
        op: AssignOperator,
        left: Typed,
        right: Typed,
        at: usize,
    ) -> Result<Typed> {
        let s = self.sema();
        let lc = s.canonical(left.0);
        let lu = s.unqualified(lc);
        let rc = s.canonical(right.0);
        let ru = s.unqualified(rc);
        let class = |s: &Sema, t: TypeId| matches!(s.ty(t), Type::Record(_) | Type::Enum(_));
        if class(s, lu) || class(s, ru) {
            let found = if op == AssignOperator::Assign {
                match s.record_of(lu) {
                    Some(_) => self.member_operator(op.function_name(), left, &[right]),
                    None => Err(EvalError::Unknown),
                }
            } else {
                self.overloaded(op.operator(), &[left, right], at)
            };
            if let Ok(v) = found {
                return Ok(v);
            }
            // A class's `=` it does not declare is the implicit one,
            // giving the object assigned to. Otherwise, no operator a
            // class gives and nothing it converts to that a built-in one
            // takes.
            let s = self.sema();
            let implicit = op == AssignOperator::Assign && s.record_of(lu).is_some();
            // An enumeration is not arithmetic, so no built-in compound
            // assignment takes one on the left.
            let enumeration = op != AssignOperator::Assign && matches!(s.ty(lu), Type::Enum(_));
            if enumeration || !implicit && (s.converts_to_nothing(lu) || s.converts_to_nothing(ru))
            {
                return Err(EvalError::Unknown);
            }
        }
        Ok((left.0, Category::LValue))
    }

    fn conditional(&mut self) -> Result<Typed> {
        let c = self.binary(0)?;
        if self.ev.eat("?") {
            let a_start = self.ev.pos;
            let a = self.expression()?;
            let a_end = self.ev.pos;
            self.ev.expect(":")?;
            let b_start = self.ev.pos;
            let b = self.assignment()?;
            let b_end = self.ev.pos;
            return self.common(a, a_start..a_end, b, b_start..b_end);
        }
        Ok(c)
    }

    /// Whether `range` is an integral constant expression evaluating to `0`
    /// (a C++ null pointer constant).
    fn is_null_constant(&mut self, range: Tokens) -> bool {
        let ctx = self.ev.ctx.clone();
        matches!(
            self.sema().evaluate(range, &ctx),
            Ok(super::Value::Integer(0, _)) | Ok(super::Value::Null)
        )
    }

    /// The type of `c ? a : b`.
    fn common(&mut self, a: Typed, a_range: Tokens, b: Typed, b_range: Tokens) -> Result<Typed> {
        let s = self.sema();
        let ac = s.canonical(a.0);
        let bc = s.canonical(b.0);
        if ac == bc {
            let category = if a.1 == b.1 { a.1 } else { Category::PRValue };
            return Ok((a.0, category));
        }
        let au = s.unqualified(ac);
        let bu = s.unqualified(bc);
        let a_ty = s.ty(au).clone();
        let b_ty = s.ty(bu).clone();
        let is_integral = |b: Builtin| {
            !matches!(
                b,
                Builtin::Void
                    | Builtin::Float
                    | Builtin::Double
                    | Builtin::LongDouble
                    | Builtin::NullPtr
            )
        };
        let ad = s.decay(a.0);
        let bd = s.decay(b.0);
        let adc = s.canonical(ad);
        let adu = s.unqualified(adc);
        let a_ptr = matches!(s.ty(adu), Type::Pointer(_));
        let bdc = s.canonical(bd);
        let bdu = s.unqualified(bdc);
        let b_ptr = matches!(s.ty(bdu), Type::Pointer(_));
        match (a_ty, b_ty) {
            (Type::Builtin(Builtin::NullPtr), _) => Ok((bd, Category::PRValue)),
            (_, Type::Builtin(Builtin::NullPtr)) => Ok((ad, Category::PRValue)),
            (Type::Builtin(_) | Type::Enum(_), Type::Builtin(_) | Type::Enum(_)) => {
                Ok((s.arithmetic(au, bu), Category::PRValue))
            }
            // A null pointer constant (`0`) with a pointer (or decayed array)
            // takes the pointer's type; any other integer + pointer is ill-formed.
            (Type::Builtin(kind), _) if is_integral(kind) && b_ptr => {
                if self.is_null_constant(a_range) {
                    Ok((bd, Category::PRValue))
                } else {
                    Err(EvalError::Unknown)
                }
            }
            (_, Type::Builtin(kind)) if is_integral(kind) && a_ptr => {
                if self.is_null_constant(b_range) {
                    Ok((ad, Category::PRValue))
                } else {
                    Err(EvalError::Unknown)
                }
            }
            _ => Ok((ad, Category::PRValue)),
        }
    }

    fn binary(&mut self, min: u8) -> Result<Typed> {
        let mut left = self.unary()?;
        while let Some(op) = BinaryOperator::from_token(self.ev.text(0)) {
            let p = op.precedence();
            if p <= min {
                break;
            }
            let at = self.ev.pos;
            self.ev.pos += 1;
            let right = self.binary(p)?;
            left = self.apply(op, left, right, at)?;
        }
        Ok(left)
    }

    /// The type of `a op b`, written at token `at`.
    fn apply(&mut self, op: BinaryOperator, a: Typed, b: Typed, at: usize) -> Result<Typed> {
        use BinaryOperator as B;
        let s = self.sema();
        if s.is_dependent(a.0) || s.is_dependent(b.0) {
            return Err(EvalError::Dependent);
        }
        let ac = s.canonical(a.0);
        let au = s.unqualified(ac);
        let bc = s.canonical(b.0);
        let bu = s.unqualified(bc);
        let class = |s: &Sema, t: TypeId| matches!(s.ty(t), Type::Record(_) | Type::Enum(_));
        if class(s, au) || class(s, bu) {
            if let Ok(v) = self.overloaded(op.operator(), &[a, b], at) {
                return Ok(v);
            }
            // No operator a class gives, and nothing it converts to that
            // a built-in one takes. (Comparisons may be rewritten from
            // `==` and `<=>`, and stay as they were.)
            let s = self.sema();
            if !(op.is_comparison() || op == B::ThreeWay)
                && (s.converts_to_nothing(au) || s.converts_to_nothing(bu))
            {
                return Err(EvalError::Unknown);
            }
        }
        let s = self.sema();
        // A class object takes part as the one type it converts to.
        let au = match s.record_of(au) {
            Some(_) => s.sole_conversion(a.0, a.1).unwrap_or(au),
            None => au,
        };
        let bu = match s.record_of(bu) {
            Some(_) => s.sole_conversion(b.0, b.1).unwrap_or(bu),
            None => bu,
        };
        let at = s.ty(au).clone();
        let bt = s.ty(bu).clone();
        let v = match op {
            B::LogicalAnd | B::LogicalOr | B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge => {
                s.builtin(Builtin::Bool)
            }
            // The comparison category `<compare>` declares.
            B::ThreeWay => {
                let pointers = matches!(at, Type::Pointer(_)) || matches!(bt, Type::Pointer(_));
                let common = s.arithmetic(au, bu);
                let float = !pointers
                    && matches!(s.ty(common), Type::Builtin(b) if !b.is_integer() && *b != Builtin::Bool);
                let name = if float {
                    "partial_ordering"
                } else {
                    "strong_ordering"
                };
                s.comparison_category(name).ok_or(EvalError::Unknown)?
            }
            B::Shl | B::Shr => s.promote(au),
            B::Sub if matches!(at, Type::Pointer(_)) && matches!(bt, Type::Pointer(_)) => {
                s.builtin(Builtin::Long)
            }
            B::Add | B::Sub if matches!(at, Type::Pointer(_)) => au,
            B::Add if matches!(bt, Type::Pointer(_)) => bu,
            B::Add | B::Sub
                if matches!(at, Type::ConstantArray { .. } | Type::IncompleteArray(_)) =>
            {
                s.decay(au)
            }
            B::PtrMemDot
            | B::PtrMemArrow
            | B::Mul
            | B::Div
            | B::Rem
            | B::Add
            | B::Sub
            | B::BitAnd
            | B::BitXor
            | B::BitOr => s.arithmetic(au, bu),
        };
        Ok((v, Category::PRValue))
    }

    /// An operator applied to operands of class or enumeration type: the
    /// overloaded operator a call picks, members, non-members and built-in
    /// candidates ranked together.
    fn overloaded(&mut self, function: Operator, operands: &[Typed], at: usize) -> Result<Typed> {
        let name = function.function_name();
        let mut members: Vec<EntityId> = vec![];
        if let Some(object) = operands.first().copied() {
            let s = self.sema();
            if let Some(r) = s.record_of(object.0)
                && let Some(def) = s.definition(r)
            {
                for f in s.lookup_member(def, name) {
                    for f in s.follow(f) {
                        if matches!(s.entity(f).kind, EntityKind::Function(_))
                            && !members.contains(&f)
                        {
                            members.push(f);
                        }
                    }
                }
            }
        }
        let scope = self.ev.ctx.scope;
        // An instantiation's ADL sees declarations made between its
        // template's definition and its instantiation.
        let before = (!self.ev.ctx.instantiating()).then_some(at);
        let s = self.sema();
        let mut candidates: Vec<EntityId> = vec![];
        for f in s.lookup_before(name, scope, Some(at)) {
            for f in s.follow(f) {
                let is_member = s
                    .entity(f)
                    .parent
                    .is_some_and(|p| matches!(s.entity(p).kind, EntityKind::Record(_)));
                if matches!(s.entity(f).kind, EntityKind::Function(_))
                    && !candidates.contains(&f)
                    && !members.contains(&f)
                    && !is_member
                {
                    candidates.push(f);
                }
            }
        }
        for f in s.adl(name, operands, before, Some(scope)) {
            if !candidates.contains(&f) && !members.contains(&f) {
                candidates.push(f);
            }
        }
        let (_, result, _, _) =
            s.choose_operator_with_result(function, &members, &candidates, operands)?;
        Ok(s.as_value(result))
    }

    /// `object.name(args)` for an operator member function.
    fn member_operator(&mut self, name: &str, object: Typed, args: &[Typed]) -> Result<Typed> {
        let s = self.sema();
        let Some(r) = s.record_of(object.0) else {
            return Err(EvalError::Unknown);
        };
        let def = s.definition(r).ok_or(EvalError::Unknown)?;
        let found = s.lookup_member(def, name);
        let mut candidates = vec![];
        for f in found {
            for f in s.follow(f) {
                if matches!(s.entity(f).kind, EntityKind::Function(_)) {
                    candidates.push(f);
                }
            }
        }
        if candidates.is_empty() {
            return Err(EvalError::Unknown);
        }
        s.call(&candidates, None, args)
    }

    fn unary(&mut self) -> Result<Typed> {
        let text = self.ev.text(0).to_string();
        match text.as_str() {
            "__extension__" => {
                self.ev.pos += 1;
                self.unary()
            }
            "!" => {
                self.ev.pos += 1;
                self.unary()?;
                Ok((self.sema().builtin(Builtin::Bool), Category::PRValue))
            }
            "-" | "+" | "~" => {
                let op = Operator::from_token(&text).ok_or(EvalError::Unknown)?;
                self.ev.pos += 1;
                let v = self.unary()?;
                if self.sema().record_of(v.0).is_some() {
                    return self.member_operator(op.function_name(), v, &[]);
                }
                Ok((self.sema().promote(v.0), Category::PRValue))
            }
            "*" => {
                self.ev.pos += 1;
                let v = self.unary()?;
                self.dereference(v)
            }
            "&" => {
                self.ev.pos += 1;
                let v = self.unary()?;
                let p = self.sema().intern(Type::Pointer(v.0));
                Ok((p, Category::PRValue))
            }
            "++" | "--" => {
                self.ev.pos += 1;
                let v = self.unary()?;
                Ok((v.0, Category::LValue))
            }
            "::" if self.ev.text(1) == "new" => {
                self.ev.pos += 1;
                self.unary()
            }
            // `new (place) T(args)`: a pointer to the type it names.
            "new" => {
                self.ev.pos += 1;
                if self.ev.at("(") {
                    let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                    self.ev.pos = close + 1;
                }
                let start = self.ev.pos;
                let mut depth = 0i32;
                while self.ev.pos < self.ev.end {
                    match self.ev.text(0) {
                        "<" => depth += 1,
                        ">" if depth > 0 => depth -= 1,
                        ">>" if depth > 0 => depth = (depth - 2).max(0),
                        "(" | "{" | "[" | ")" | "]" | "}" | ";" | "," if depth == 0 => break,
                        _ => {}
                    }
                    self.ev.pos += 1;
                }
                let t = Parser::type_in(&self.ev.sema.tokens, start..self.ev.pos)
                    .ok_or(EvalError::Unknown)?;
                let ctx = self.ev.ctx.clone();
                let ty = self.sema().resolve_type(&t, &ctx);
                if self.ev.at("[") || self.ev.at("(") || self.ev.at("{") {
                    let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                    self.ev.pos = close + 1;
                }
                let p = self.sema().intern(Type::Pointer(ty));
                Ok((p, Category::PRValue))
            }
            "sizeof" | "alignof" | "__alignof__" | "__alignof" | "_Alignof" | "__datasizeof" => {
                self.ev.pos += 1;
                self.ev.eat("...");
                if self.ev.at("(") {
                    let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                    self.ev.pos = close + 1;
                } else {
                    self.unary()?;
                }
                Ok((
                    self.sema().builtin(Builtin::UnsignedLong),
                    Category::PRValue,
                ))
            }
            "noexcept" => {
                self.ev.pos += 1;
                let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                self.ev.pos = close + 1;
                Ok((self.sema().builtin(Builtin::Bool), Category::PRValue))
            }
            "throw" => {
                self.ev.pos += 1;
                if !matches!(self.ev.text(0), ")" | "," | ":" | ";" | "") {
                    self.assignment()?;
                }
                Ok((self.sema().builtin(Builtin::Void), Category::PRValue))
            }
            "(" => {
                // A C-style cast, or parentheses.
                let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                let inner = self.ev.pos + 1..close;
                if let Some(t) = Parser::type_in(&self.ev.sema.tokens, inner.clone())
                    && self.ev.names_a_type(&t)
                    && close + 1 < self.ev.end
                    && !matches!(
                        &*self.ev.sema.tokens[close + 1].text,
                        ")" | ","
                            | "/"
                            | "?"
                            | ":"
                            | "|"
                            | "<"
                            | ">"
                            | "=="
                            | "."
                            | "->"
                            | "["
                            | "&&"
                            | "||"
                            | "="
                            | "..."
                    )
                {
                    self.ev.pos = close + 1;
                    let ctx = self.ev.ctx.clone();
                    let ty = self.sema().resolve_type(&t, &ctx);
                    self.unary()?;
                    return Ok(self.sema().as_value(ty));
                }
                let operand = self.primary()?;
                let operand = self.postfix(operand)?;
                self.value(operand)
            }
            _ => {
                let operand = self.primary()?;
                let operand = self.postfix(operand)?;
                self.value(operand)
            }
        }
    }

    /// `*v`.
    fn dereference(&mut self, v: Typed) -> Result<Typed> {
        let s = self.sema();
        let c = s.canonical(v.0);
        let u = s.unqualified(c);
        match s.ty(u).clone() {
            Type::Pointer(p) => Ok((p, Category::LValue)),
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                Ok((element, Category::LValue))
            }
            Type::Record(_) => self.member_operator(Operator::Star.function_name(), v, &[]),
            _ if s.is_dependent(u) => Err(EvalError::Dependent),
            _ => Err(EvalError::Unknown),
        }
    }

    /// An operand as a value: a function named and not called is an
    /// lvalue of its type.
    fn value(&mut self, operand: Operand) -> Result<Typed> {
        match operand {
            Operand::Value(t, c) => Ok((t, c)),
            Operand::Overload { candidates, .. } => match candidates.as_slice() {
                [f] => {
                    let f = *f;
                    let s = self.sema();
                    let EntityKind::Function(func) = s.entity(f).kind.clone() else {
                        return Err(EvalError::Unknown);
                    };
                    let ctx = s.context_of(f);
                    let t = s.resolve_type(&func.ty, &ctx);
                    Ok((t, Category::LValue))
                }
                _ => Err(EvalError::Unknown),
            },
            Operand::Type(t) => {
                if self.sema().is_dependent(t) {
                    Err(EvalError::Dependent)
                } else {
                    Err(EvalError::Unknown)
                }
            }
        }
    }

    /// The arguments of a call or braced list beginning at the bracket at
    /// `self.ev.pos`, packs expanded.
    fn arguments(&mut self) -> Result<Vec<Typed>> {
        let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
        let pieces = self.ev.split(self.ev.pos + 1, close);
        self.ev.pos = close + 1;
        let ctx = self.ev.ctx.clone();
        let mut out = vec![];
        for p in pieces {
            if p.is_empty() {
                continue;
            }
            // A braced list: its items' types, until the parameter it
            // initializes is known.
            if self.ev.sema.tokens[p.start].is("{") && self.ev.matching(p.start) == Some(p.end - 1)
            {
                let resume = self.ev.pos;
                self.ev.pos = p.start;
                let items = self.arguments();
                self.ev.pos = resume;
                let t = self.sema().intern(Type::InitList(Rc::from(items?)));
                out.push((t, Category::PRValue));
                continue;
            }
            if self.ev.sema.tokens[p.end - 1].is("...") {
                let pattern = p.start..p.end - 1;
                for env in self.expansions(pattern.clone())? {
                    out.push(self.sub(pattern.clone(), &Context::new(ctx.scope, Some(env)))?);
                }
                continue;
            }
            out.push(self.sub(p, &ctx)?);
        }
        Ok(out)
    }

    /// The environments a pack expansion's pattern is read in, one for
    /// each element of the packs it names.
    fn expansions(&mut self, pattern: Tokens) -> Result<Vec<Rc<Env>>> {
        let ctx = self.ev.ctx.clone();
        self.sema().expansion_envs(pattern, &ctx)
    }

    /// The type and category invoking `f` with `args` gives, as
    /// `std::invoke` does: a pointer to a member function or data member
    /// on the first argument (an object or a pointer to one), else a call.
    fn invoked(&mut self, f: Typed, args: &[Typed]) -> Result<Typed> {
        let s = self.sema();
        let fc = s.canonical(f.0);
        let fc = s.remove_reference(fc);
        let fc = s.canonical(fc);
        let fu = s.unqualified(fc);
        match s.ty(fu).clone() {
            Type::MemberPointer { class, pointee } => {
                let object = *args.first().ok_or(EvalError::Unknown)?;
                let oc = s.canonical(object.0);
                let oc = s.remove_reference(oc);
                let oc = s.canonical(oc);
                let ou = s.unqualified(oc);
                // Through a pointer, an lvalue; else the object's own.
                let (object_type, category) = match *s.ty(ou) {
                    Type::Pointer(p) => (s.canonical(p), Category::LValue),
                    _ => (oc, object.1),
                };
                // The object is of the member's class, or derived from it.
                let owner = s.canonical(class);
                let owner = s.unqualified(owner);
                let of = s.unqualified(object_type);
                let fits = of == owner
                    || match (s.record_of(of), s.record_of(owner)) {
                        (Some(d), Some(b)) => s.derives_from(d, b),
                        _ => false,
                    };
                if !fits {
                    return Err(EvalError::Unknown);
                }
                let pc = s.canonical(pointee);
                if let Type::Function { .. } = s.ty(pc).clone() {
                    return Self::function_called(s, pc, &args[1..]);
                }
                if args.len() != 1 {
                    return Err(EvalError::Unknown);
                }
                let constant = matches!(*s.ty(object_type), Type::Qualified { constant: true, .. });
                let t = s.qualify(pointee, constant, false);
                Ok((
                    t,
                    if category == Category::LValue {
                        Category::LValue
                    } else {
                        Category::XValue
                    },
                ))
            }
            Type::Function { .. } => Self::function_called(s, fu, args),
            Type::Pointer(p) => {
                let pc = s.canonical(p);
                match s.ty(pc).clone() {
                    Type::Function { .. } => Self::function_called(s, pc, args),
                    _ => Err(EvalError::Unknown),
                }
            }
            Type::Record(_) => self.member_operator(Operator::Call.function_name(), f, args),
            Type::Overloaded(candidates) => s.call(&candidates, None, args),
            _ if s.is_dependent(fu) => Err(EvalError::Dependent),
            _ => Err(EvalError::Unknown),
        }
    }

    /// A call of a function of type `function` with `args`: its result,
    /// when each argument converts to its parameter and their numbers
    /// agree.
    fn function_called(s: &mut Sema, function: TypeId, args: &[Typed]) -> Result<Typed> {
        let Type::Function {
            result,
            parameters,
            variadic,
        } = s.ty(function).clone()
        else {
            return Err(EvalError::Unknown);
        };
        if args.len() < parameters.len() || args.len() > parameters.len() && !variadic {
            return Err(EvalError::Unknown);
        }
        for (p, a) in parameters.iter().zip(args) {
            s.rank(*p, *a).ok_or(EvalError::Unknown)?;
        }
        Ok(s.as_value(result))
    }

    fn postfix(&mut self, mut operand: Operand) -> Result<Operand> {
        loop {
            match self.ev.text(0) {
                "(" => {
                    let args = self.arguments()?;
                    operand = match operand {
                        Operand::Overload {
                            mut candidates,
                            arguments,
                            name,
                        } => {
                            if let Some(name) = name {
                                for f in self.sema().adl(&name, &args, None, None) {
                                    if !candidates.contains(&f) {
                                        candidates.push(f);
                                    }
                                }
                            }
                            let (t, c) =
                                self.sema().call(&candidates, arguments.as_deref(), &args)?;
                            Operand::Value(t, c)
                        }
                        Operand::Type(t) => {
                            let t = self.deduced(t, &args)?;
                            let t = self.constructed(t)?;
                            Operand::Value(t, Category::PRValue)
                        }
                        Operand::Value(t, c) => {
                            let s = self.sema();
                            let tc = s.canonical(t);
                            let tu = s.unqualified(tc);
                            match s.ty(tu).clone() {
                                Type::Function { .. } => {
                                    let (t, c) = Self::function_called(s, tu, &args)?;
                                    Operand::Value(t, c)
                                }
                                Type::Pointer(f) => {
                                    let fc = s.canonical(f);
                                    match s.ty(fc).clone() {
                                        Type::Function { .. } => {
                                            let (t, c) = Self::function_called(s, fc, &args)?;
                                            Operand::Value(t, c)
                                        }
                                        _ => return Err(EvalError::Unknown),
                                    }
                                }
                                Type::Record(_) => {
                                    let (t, c) = self.member_operator(
                                        Operator::Call.function_name(),
                                        (t, c),
                                        &args,
                                    )?;
                                    Operand::Value(t, c)
                                }
                                _ if s.is_dependent(tu) => return Err(EvalError::Dependent),
                                _ => return Err(EvalError::Unknown),
                            }
                        }
                    };
                }
                "{" => match operand {
                    Operand::Type(t) => {
                        let t = if self.sema().deducible_template(t).is_some() {
                            let args = self.arguments()?;
                            self.deduced(t, &args)?
                        } else {
                            let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                            self.ev.pos = close + 1;
                            t
                        };
                        let t = self.constructed(t)?;
                        operand = Operand::Value(t, Category::PRValue);
                    }
                    _ => break,
                },
                "[" => {
                    let v = self.value(operand)?;
                    let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                    let index = self.sub(self.ev.pos + 1..close, &self.ev.ctx.clone())?;
                    self.ev.pos = close + 1;
                    let s = self.sema();
                    let c = s.canonical(v.0);
                    let u = s.unqualified(c);
                    operand = match *s.ty(u) {
                        Type::Pointer(e)
                        | Type::ConstantArray { element: e, .. }
                        | Type::IncompleteArray(e) => Operand::Value(e, Category::LValue),
                        Type::Record(_) => {
                            let (t, c) = self.member_operator(
                                Operator::Subscript.function_name(),
                                v,
                                &[index],
                            )?;
                            Operand::Value(t, c)
                        }
                        _ => return Err(EvalError::Unknown),
                    };
                }
                "." | "->" => {
                    let arrow = self.ev.at("->");
                    self.ev.pos += 1;
                    let mut object = self.value(operand)?;
                    if arrow {
                        let s = self.sema();
                        let c = s.canonical(object.0);
                        let u = s.unqualified(c);
                        object = match *s.ty(u) {
                            Type::Pointer(p) => (p, Category::LValue),
                            Type::Record(_) => {
                                let p = self.member_operator(
                                    Operator::Arrow.function_name(),
                                    object,
                                    &[],
                                )?;
                                self.dereference(p)?
                            }
                            _ => return Err(EvalError::Unknown),
                        };
                    }
                    self.ev.eat("template");
                    operand = self.member(object)?;
                }
                "++" | "--" => {
                    let v = self.value(operand)?;
                    self.ev.pos += 1;
                    operand = Operand::Value(v.0, Category::PRValue);
                }
                _ => break,
            }
        }
        Ok(operand)
    }

    /// `object.name`: a data member's value, or member functions to call.
    /// The type an object of type `t` initialized with `args` has: `t`,
    /// or for a class template's name, the specialization deduced.
    /// `t`, made by `T(...)` or `T{...}`: a class must be complete to be
    /// made, so `std::tuple_size<T>()` is no expression where the
    /// specialization is never defined.
    fn constructed(&mut self, t: TypeId) -> Result<TypeId> {
        let s = self.sema();
        if s.is_dependent(t) {
            return Err(EvalError::Dependent);
        }
        let c = s.canonical(t);
        let u = s.unqualified(c);
        if matches!(s.ty(u), Type::Record(_))
            && s.record_of(u).and_then(|r| s.definition(r)).is_none()
        {
            return Err(EvalError::Unknown);
        }
        Ok(t)
    }

    fn deduced(&mut self, t: TypeId, args: &[Typed]) -> Result<TypeId> {
        let s = self.sema();
        match s.deducible_template(t) {
            Some(template) => s.deduce_class(template, args).ok_or(EvalError::Unknown),
            None => Ok(t),
        }
    }

    fn member(&mut self, object: Typed) -> Result<Operand> {
        let name = self.ev.read_name()?;
        let s = self.sema();
        if s.is_dependent(object.0) {
            return Err(EvalError::Dependent);
        }
        let r = s.record_of(object.0).ok_or(EvalError::Unknown)?;
        let def = s.definition(r).ok_or(EvalError::Unknown)?;
        let crate::syntax::UnqualifiedName::Identifier(ident) = &name.last().name else {
            let text = super::builder::spelling(&name);
            return self.member_named(def, &text, object, &name);
        };
        let ident = ident.clone();
        self.member_named(def, &ident, object, &name)
    }

    fn member_named(
        &mut self,
        def: EntityId,
        ident: &str,
        object: Typed,
        name: &crate::syntax::Name,
    ) -> Result<Operand> {
        let ctx = self.ev.ctx.clone();
        let s = self.sema();
        let found = s.lookup_member(def, ident);
        let mut functions = vec![];
        for f in found {
            for f in s.follow(f) {
                match s.entity(f).kind.clone() {
                    EntityKind::Field(_) => {
                        let t = s.declared_type(f);
                        self.member = Some((t, self.ev.pos));
                        let s = self.sema();
                        let (t, c) = s.as_value(t);
                        let c = if c == Category::PRValue { object.1 } else { c };
                        let constant =
                            matches!(s.ty(object.0), Type::Qualified { constant: true, .. });
                        let t = s.qualify(t, constant, false);
                        return Ok(Operand::Value(t, c));
                    }
                    EntityKind::Variable(_) => {
                        let t = s.declared_type(f);
                        let (t, _) = s.as_value(t);
                        return Ok(Operand::Value(t, Category::LValue));
                    }
                    EntityKind::Enumerator { .. } => {
                        let parent = s.entity(f).parent.unwrap_or(EntityId::UNIT);
                        let t = s.type_of_entity(parent);
                        return Ok(Operand::Value(t, Category::PRValue));
                    }
                    EntityKind::Function(_) => functions.push(f),
                    _ => {}
                }
            }
        }
        if functions.is_empty() {
            return Err(EvalError::Unknown);
        }
        let arguments = name
            .last()
            .arguments
            .as_ref()
            .map(|a| s.resolve_arguments(a, &ctx));
        Ok(Operand::Overload {
            candidates: functions,
            arguments,
            name: None,
        })
    }

    fn primary(&mut self) -> Result<Operand> {
        if self.ev.pos >= self.ev.end {
            return Err(EvalError::Unknown);
        }
        let token = self.ev.sema.tokens[self.ev.pos].clone();
        // A lambda that captures nothing, as `decltype([] {})` names it: a
        // closure type of its own. One that captures is the lowering's to
        // make, which knows what it captures.
        if &*token.text == "["
            && let Some(lambda) =
                crate::Parser::lambda_in(&self.ev.sema.tokens, self.ev.pos, self.ev.end)
            && lambda.captures.is_empty()
        {
            let at = self.ev.pos;
            let ctx = self.ev.ctx.clone();
            let record = self.sema().closure(at, &lambda, &ctx, &[]);
            self.ev.pos = lambda.body.end;
            let t = self.sema().type_of_entity(record);
            return Ok(Operand::Value(t, Category::PRValue));
        }
        match token.kind {
            TokenKind::Number => {
                self.ev.pos += 1;
                let s = self.sema();
                let t = match number(&token.text) {
                    Some((_, b)) => s.builtin(b),
                    None => {
                        let lower = token.text.to_ascii_lowercase();
                        let b = if lower.ends_with('f') && !lower.starts_with("0x") {
                            Builtin::Float
                        } else if lower.ends_with('l') {
                            Builtin::LongDouble
                        } else {
                            Builtin::Double
                        };
                        s.builtin(b)
                    }
                };
                return Ok(Operand::Value(t, Category::PRValue));
            }
            TokenKind::Character => {
                self.ev.pos += 1;
                let b = if token.text.starts_with("u8") {
                    Builtin::Char8
                } else if token.text.starts_with('u') {
                    Builtin::Char16
                } else if token.text.starts_with('U') {
                    Builtin::Char32
                } else if token.text.starts_with('L') {
                    Builtin::WChar
                } else {
                    Builtin::Char
                };
                let _ = character(&token.text);
                let t = self.sema().builtin(b);
                return Ok(Operand::Value(t, Category::PRValue));
            }
            TokenKind::String => {
                let mut length = 0u64;
                while self.ev.pos < self.ev.end
                    && self.ev.sema.tokens[self.ev.pos].kind == TokenKind::String
                {
                    length += string_length(&self.ev.sema.tokens[self.ev.pos].text);
                    self.ev.pos += 1;
                }
                let s = self.sema();
                let c = s.builtin(Builtin::Char);
                let c = s.qualify(c, true, false);
                let t = s.intern(Type::ConstantArray {
                    element: c,
                    size: length + 1,
                });
                return Ok(Operand::Value(t, Category::LValue));
            }
            _ => {}
        }
        let text = token.text.clone();
        match &*text {
            "__func__" | "__FUNCTION__" | "__PRETTY_FUNCTION__" => {
                self.ev.pos += 1;
                let scope = self.ev.ctx.scope;
                let s = self.sema();
                let length = s
                    .function_name_text(scope, &*text == "__PRETTY_FUNCTION__")
                    .len();
                let c = s.builtin(Builtin::Char);
                let c = s.qualify(c, true, false);
                let t = s.intern(Type::ConstantArray {
                    element: c,
                    size: length as u64 + 1,
                });
                Ok(Operand::Value(t, Category::LValue))
            }
            "true" | "false" => {
                self.ev.pos += 1;
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::Bool),
                    Category::PRValue,
                ))
            }
            // A requires-expression is a `bool` prvalue.
            "requires" => {
                self.ev.pos += 1;
                if self.ev.at("(") {
                    self.ev.pos = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)? + 1;
                }
                if !self.ev.at("{") {
                    return Err(EvalError::Unknown);
                }
                self.ev.pos = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)? + 1;
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::Bool),
                    Category::PRValue,
                ))
            }
            "nullptr" | "__null" => {
                self.ev.pos += 1;
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::NullPtr),
                    Category::PRValue,
                ))
            }
            "this" => {
                self.ev.pos += 1;
                let scope = self.ev.ctx.scope;
                let s = self.sema();
                let mut current = Some(scope);
                while let Some(c) = current {
                    // In a lambda's body, `this` is the enclosing object.
                    if s.record(c).is_some() && !s.is_closure(c) {
                        let t = s.type_of_entity(c);
                        let p = s.intern(Type::Pointer(t));
                        return Ok(Operand::Value(p, Category::PRValue));
                    }
                    current = s.entity(c).parent;
                }
                Err(EvalError::Unknown)
            }
            "static_cast" | "const_cast" | "reinterpret_cast" | "dynamic_cast" => {
                self.ev.pos += 1;
                self.ev.expect("<")?;
                let (close, next) = self
                    .ev
                    .closing_angle(self.ev.pos)
                    .ok_or(EvalError::Unknown)?;
                let t = Parser::type_in(&self.ev.sema.tokens, self.ev.pos..close)
                    .ok_or(EvalError::Unknown)?;
                self.ev.pos = next;
                let ctx = self.ev.ctx.clone();
                let ty = self.sema().resolve_type(&t, &ctx);
                if !self.ev.at("(") {
                    return Err(EvalError::Unknown);
                }
                let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                self.ev.pos = close + 1;
                let (t, c) = self.sema().as_value(ty);
                Ok(Operand::Value(t, c))
            }
            "(" => {
                let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                let inner = self.ev.pos + 1..close;
                if let Some(v) = self.fold(inner.clone())? {
                    self.ev.pos = close + 1;
                    return Ok(Operand::Value(v.0, v.1));
                }
                let ctx = self.ev.ctx.clone();
                let v = self.sub(inner, &ctx)?;
                self.ev.pos = close + 1;
                Ok(Operand::Value(v.0, v.1))
            }
            "__builtin_huge_val" | "__builtin_inf" | "__builtin_nan" => {
                self.skip_call();
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::Double),
                    Category::PRValue,
                ))
            }
            "__builtin_huge_valf" | "__builtin_inff" | "__builtin_nanf" => {
                self.skip_call();
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::Float),
                    Category::PRValue,
                ))
            }
            "__builtin_LINE" | "__builtin_COLUMN" => {
                self.skip_call();
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::UnsignedInt),
                    Category::PRValue,
                ))
            }
            "__builtin_FILE" | "__builtin_FILE_NAME" | "__builtin_FUNCTION" => {
                self.skip_call();
                let s = self.sema();
                let char_ = s.builtin(Builtin::Char);
                let const_char = s.qualify(char_, true, false);
                let t = s.intern(Type::Pointer(const_char));
                Ok(Operand::Value(t, Category::PRValue))
            }
            "__builtin_offsetof" | "__builtin_object_size" | "__builtin_strlen" => {
                self.skip_call();
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::UnsignedLong),
                    Category::PRValue,
                ))
            }
            "__builtin_expect" | "__builtin_expect_with_probability" => {
                self.skip_call();
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::Long),
                    Category::PRValue,
                ))
            }
            // `std::invoke`'s: what calling the first with the rest gives.
            "__builtin_invoke" => {
                self.ev.pos += 1;
                let args = self.arguments()?;
                let (f, rest) = args.split_first().ok_or(EvalError::Unknown)?;
                let (t, c) = self.invoked(*f, rest)?;
                Ok(Operand::Value(t, c))
            }
            "__builtin_addressof" | "__builtin_launder" | "__builtin_assume_aligned" => {
                self.ev.pos += 1;
                let args = self.arguments()?;
                let first = *args.first().ok_or(EvalError::Unknown)?;
                let t = if &*text == "__builtin_addressof" {
                    self.sema().intern(Type::Pointer(first.0))
                } else {
                    first.0
                };
                Ok(Operand::Value(t, Category::PRValue))
            }
            "__builtin_return_address"
            | "__builtin_frame_address"
            | "__builtin_extract_return_addr"
            | "__builtin_frob_return_addr" => {
                self.skip_call();
                let s = self.sema();
                let void = s.builtin(Builtin::Void);
                let t = s.intern(Type::Pointer(void));
                Ok(Operand::Value(t, Category::PRValue))
            }
            "__builtin_clear_padding" => {
                self.skip_call();
                let void = self.sema().builtin(Builtin::Void);
                Ok(Operand::Value(void, Category::PRValue))
            }
            t if t.starts_with("__c11_atomic_") => {
                let op = t["__c11_atomic_".len()..].to_string();
                self.ev.pos += 1;
                let args = self.arguments()?;
                let result = match op.as_str() {
                    "init" | "store" | "thread_fence" | "signal_fence" => {
                        self.sema().builtin(Builtin::Void)
                    }
                    "is_lock_free" | "compare_exchange_strong" | "compare_exchange_weak" => {
                        self.sema().builtin(Builtin::Bool)
                    }
                    // The value the atomic object holds.
                    _ => {
                        let first = args.first().ok_or(EvalError::Unknown)?.0;
                        let c = self.sema().canonical(first);
                        let Type::Pointer(pointee) = self.sema().ty(c).clone() else {
                            return Err(EvalError::Unknown);
                        };
                        let pointee = self.sema().canonical(pointee);
                        let pointee = self.sema().unqualified(pointee);
                        match self.sema().ty(pointee).clone() {
                            Type::Atomic(inner) => {
                                let inner = self.sema().canonical(inner);
                                self.sema().unqualified(inner)
                            }
                            _ => pointee,
                        }
                    }
                };
                Ok(Operand::Value(result, Category::PRValue))
            }
            "__builtin_bit_cast" => {
                self.ev.pos += 1;
                let close = self.ev.matching(self.ev.pos).ok_or(EvalError::Unknown)?;
                let pieces = self.ev.split(self.ev.pos + 1, close);
                let first = pieces.first().cloned().ok_or(EvalError::Unknown)?;
                let t = Parser::type_in(&self.ev.sema.tokens, first).ok_or(EvalError::Unknown)?;
                self.ev.pos = close + 1;
                let ctx = self.ev.ctx.clone();
                let ty = self.sema().resolve_type(&t, &ctx);
                Ok(Operand::Value(ty, Category::PRValue))
            }
            "__builtin_constant_p" | "__builtin_is_constant_evaluated" => {
                self.skip_call();
                let b = if &*text == "__builtin_constant_p" {
                    Builtin::Int
                } else {
                    Builtin::Bool
                };
                Ok(Operand::Value(self.sema().builtin(b), Category::PRValue))
            }
            t if (t.starts_with("__is_")
                || t.starts_with("__has_")
                || t.starts_with("__reference_"))
                && self
                    .ev
                    .sema
                    .tokens
                    .get(self.ev.pos + 1)
                    .is_some_and(|n| n.is("(")) =>
            {
                self.skip_call();
                Ok(Operand::Value(
                    self.sema().builtin(Builtin::Bool),
                    Category::PRValue,
                ))
            }
            // `typename T::U(x)`: the name that follows is a type's.
            "typename" => {
                self.ev.pos += 1;
                self.named()
            }
            _ if token.kind == TokenKind::Identifier || token.is("::") => self.named(),
            _ => Err(EvalError::Unknown),
        }
    }

    /// Skips a built-in's name and its parenthesized arguments.
    fn skip_call(&mut self) {
        self.ev.pos += 1;
        if self.ev.at("(")
            && let Some(close) = self.ev.matching(self.ev.pos)
        {
            self.ev.pos = close + 1;
        }
    }

    /// A name used as an expression.
    fn named(&mut self) -> Result<Operand> {
        let name = self.ev.read_name()?;
        let ctx = self.ev.ctx.clone();
        let s = self.sema();
        // A requires-expression's parameter, or a local of the body being
        // lowered.
        if !name.global
            && name.parts.len() == 1
            && name.last().arguments.is_none()
            && let Some(i) = name.identifier()
            && let Some(t) = s.named_type_in(ctx.scope, i)
        {
            let (t, _) = s.as_value(t);
            return Ok(Operand::Value(t, Category::LValue));
        }
        // A parameter of the function the expression is in: in a trailing
        // return type, or a return statement read for an `auto` result.
        if !name.global
            && name.parts.len() == 1
            && name.last().arguments.is_none()
            && let Some(i) = name.identifier()
            && let Some(t) = s.function_parameter(i, &ctx)
        {
            let t = t?;
            let (t, _) = s.as_value(t);
            return Ok(Operand::Value(t, Category::LValue));
        }
        let Some((found, qualifier)) = s.resolve_name(&name, &ctx) else {
            // A function only argument-dependent lookup finds.
            if name.parts.len() == 1
                && !name.global
                && let crate::syntax::UnqualifiedName::Identifier(i) = &name.last().name
            {
                let arguments = name
                    .last()
                    .arguments
                    .as_ref()
                    .map(|a| s.resolve_arguments(a, &ctx));
                return Ok(Operand::Overload {
                    candidates: vec![],
                    arguments,
                    name: Some(i.clone()),
                });
            }
            return Err(EvalError::Unknown);
        };
        let e = match found {
            Found::Type(t) => return Ok(Operand::Type(t)),
            Found::Entity(e) => e,
        };
        match s.entity(e).kind.clone() {
            EntityKind::Record(_) | EntityKind::Enumeration(_) | EntityKind::Alias(_) => {
                let t = s.type_of_entity(e);
                let t = if qualifier.is_empty() {
                    t
                } else {
                    s.intern(Type::Elaborated {
                        qualifier,
                        named: t,
                    })
                };
                Ok(Operand::Type(t))
            }
            // A concept-id: a `bool` prvalue.
            EntityKind::Concept if name.last().arguments.is_some() => {
                let t = s.intern(Type::Builtin(Builtin::Bool));
                Ok(Operand::Value(t, Category::PRValue))
            }
            EntityKind::Variable(v) => {
                if let Some(args) = &name.last().arguments
                    && v.parameters.is_some()
                {
                    // A variable template's specialization.
                    let args = s.resolve_arguments(args, &ctx);
                    if args.iter().any(|a| s.arg_is_dependent(a)) {
                        return Err(EvalError::Dependent);
                    }
                    let mut env = s.env_of(e).map(|x| (*x).clone()).unwrap_or_default();
                    let params = s.parameters_of(e).map(|p| p.to_vec()).unwrap_or_default();
                    s.bind(&params, &args, &mut env);
                    let t = s.resolve_type(&v.ty, &Context::new(e, Some(Rc::new(env))));
                    let (t, _) = s.as_value(t);
                    return Ok(Operand::Value(t, Category::LValue));
                }
                let t = s.declared_type(e);
                let (t, _) = s.as_value(t);
                Ok(Operand::Value(t, Category::LValue))
            }
            EntityKind::Field(_) => {
                let t = s.declared_type(e);
                let (t, _) = s.as_value(t);
                Ok(Operand::Value(t, Category::LValue))
            }
            EntityKind::Enumerator { .. } => {
                let parent = s.entity(e).parent.unwrap_or(EntityId::UNIT);
                let t = s.type_of_entity(parent);
                Ok(Operand::Value(t, Category::PRValue))
            }
            EntityKind::TemplateParameter(tp) => {
                if let Some(Arg::Value(v) | Arg::Written(v, _)) =
                    ctx.env.as_ref().and_then(|env| env.get(e)).cloned()
                {
                    let t = s.value_type(v)?;
                    return Ok(Operand::Value(t, Category::PRValue));
                }
                match (tp.kind, &tp.ty) {
                    (ParameterKind::Value, Some(ty)) => {
                        let t = s.resolve_type(ty, &ctx);
                        if s.is_dependent(t) {
                            return Err(EvalError::Dependent);
                        }
                        Err(EvalError::Dependent)
                    }
                    _ => Err(EvalError::Dependent),
                }
            }
            EntityKind::Function(_) => {
                let candidates = self.overload_set(&name, e);
                let s = self.sema();
                let arguments = name
                    .last()
                    .arguments
                    .as_ref()
                    .map(|a| s.resolve_arguments(a, &ctx));
                let adl = (name.parts.len() == 1 && !name.global)
                    .then(|| super::builder::spelling(&name));
                Ok(Operand::Overload {
                    candidates,
                    arguments,
                    name: adl,
                })
            }
            _ => Err(EvalError::Unknown),
        }
    }

    /// All the functions a name that found function `e` names.
    fn overload_set(&mut self, name: &crate::syntax::Name, e: EntityId) -> Vec<EntityId> {
        let spelled = super::builder::spelling(name);
        let scope_here = self.ev.ctx.scope;
        let s = self.sema();
        let mut found = match s.entity(e).parent {
            Some(p) => {
                let scope = match s.entity(p).kind {
                    EntityKind::Namespace { first, .. } => first,
                    _ => p,
                };
                if name.parts.len() == 1 && !name.global {
                    s.lookup(&spelled, scope_here)
                } else {
                    s.lookup_in(scope, &spelled)
                }
            }
            None => vec![e],
        };
        // A qualified name's overloads are those of the scope it names
        // (`std::sqrt`: `std`'s `using ::sqrt;` beside its own
        // `float sqrt(float)`), wherever a using-declaration among them
        // leads.
        if name.parts.len() > 1 {
            let ctx = self.ev.ctx.clone();
            let s = self.sema();
            found.extend(s.qualified_lookup(name, &ctx));
        }
        let s = self.sema();
        let mut out = vec![];
        for f in found {
            for f in s.follow(f) {
                if matches!(s.entity(f).kind, EntityKind::Function(_)) && !out.contains(&f) {
                    out.push(f);
                }
            }
        }
        if name.parts.len() > 1 {
            s.seen_at(&mut out, name.last().at);
        }
        if out.is_empty() {
            out.push(e);
        }
        out
    }

    /// A fold expression's type, when the parenthesized `inner` is one:
    /// `(e op ...)`, `(... op e)` or `(e op ... op init)`.
    fn fold(&mut self, inner: Tokens) -> Result<Option<Typed>> {
        let at = inner.start;
        let ctx = self.ev.ctx.clone();
        let Some(f) = self.sema().fold_in(inner, &ctx) else {
            return Ok(None);
        };
        let items = self.fold_items(f.pattern)?;
        let init = match f.init {
            Some(i) => Some(self.sub(i, &ctx)?),
            None => None,
        };
        self.combine(f.op, items, init, f.right, at).map(Some)
    }

    fn fold_items(&mut self, pattern: Tokens) -> Result<Vec<Typed>> {
        let scope = self.ev.ctx.scope;
        let mut out = vec![];
        for env in self.expansions(pattern.clone())? {
            out.push(self.sub(pattern.clone(), &Context::new(scope, Some(env)))?);
        }
        Ok(out)
    }

    /// Folds the items' types with an operator, from the right for a right
    /// fold, the initial value at the far end.
    fn combine(
        &mut self,
        op: FoldOperator,
        mut items: Vec<Typed>,
        init: Option<Typed>,
        right: bool,
        at: usize,
    ) -> Result<Typed> {
        if let Some(i) = init {
            if right {
                items.push(i);
            } else {
                items.insert(0, i);
            }
        }
        if items.is_empty() {
            let b = match op {
                FoldOperator::Binary(BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr) => {
                    Builtin::Bool
                }
                FoldOperator::Comma => Builtin::Void,
                _ => return Err(EvalError::Unknown),
            };
            return Ok((self.sema().builtin(b), Category::PRValue));
        }
        if right {
            let mut acc = items.pop().expect("an item");
            while let Some(x) = items.pop() {
                acc = self.fold_step(op, x, acc, at)?;
            }
            Ok(acc)
        } else {
            let mut it = items.into_iter();
            let mut acc = it.next().expect("an item");
            for x in it {
                acc = self.fold_step(op, acc, x, at)?;
            }
            Ok(acc)
        }
    }

    /// The type of `a op b` for one step of a fold, written at token `at`.
    fn fold_step(&mut self, op: FoldOperator, a: Typed, b: Typed, at: usize) -> Result<Typed> {
        match op {
            FoldOperator::Comma => self.comma(a, b, at),
            FoldOperator::Binary(op) => self.apply(op, a, b, at),
            FoldOperator::Assign(op) => self.assigned(op, a, b, at),
        }
    }
}

/// How many characters a string literal's token holds, escapes counted
/// once.
fn string_length(text: &str) -> u64 {
    let Some(open) = text.find('"') else { return 0 };
    let close = text.rfind('"').unwrap_or(text.len());
    if close <= open {
        return 0;
    }
    let body = &text[open + 1..close];
    if text[..open].ends_with('R') {
        let inner = body.find('(').map(|i| &body[i + 1..]).unwrap_or(body);
        let inner = inner.rfind(')').map(|i| &inner[..i]).unwrap_or(inner);
        return inner.len() as u64;
    }
    // A narrow string's elements are its bytes, as the lowering stores
    // them; a wide one's, its characters.
    let prefix = &text[..open];
    let narrow = !(prefix.ends_with('u') || prefix.ends_with('U') || prefix.ends_with('L'));
    if narrow {
        return crate::string_literal::string_bytes(text).len() as u64;
    }
    let mut n = 0;
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            n += 1;
            continue;
        }
        match chars.next() {
            // `\x41`: every hexadecimal digit after it.
            Some('x') => {
                while chars.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                    chars.next();
                }
            }
            // `\101`: up to three octal digits.
            Some(d) if d.is_digit(8) => {
                for _ in 0..2 {
                    if chars.peek().is_some_and(|c| c.is_digit(8)) {
                        chars.next();
                    }
                }
            }
            // `\u00e9`, `\U0001f600`: one character.
            Some(u @ ('u' | 'U')) => {
                let digits = if u == 'u' { 4 } else { 8 };
                for _ in 0..digits {
                    if chars.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                        chars.next();
                    }
                }
            }
            _ => {}
        }
        n += 1;
    }
    n
}
