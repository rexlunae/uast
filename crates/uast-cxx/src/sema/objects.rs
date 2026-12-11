//! Constants of class type: built by a class's constructor or member by
//! member, and read member by member.

use std::rc::Rc;

use super::{
    Builtin, Category, Context, EntityId, EntityKind, EvalError, Evaluator, Object, ObjectId, Sema,
    Type, TypeId, Value,
};
use crate::syntax::{Definition, Tokens, TypeName};

type Result<T> = std::result::Result<T, EvalError>;

impl Sema {
    /// The value of a constant of class type, the same value each time
    /// for the same members.
    pub(crate) fn object_value(&mut self, o: Object) -> Value {
        if let Some(id) = self.object_ids.get(&o) {
            return Value::Object(*id);
        }
        let id = ObjectId(self.objects.len() as u32);
        self.objects.push(o.clone());
        self.object_ids.insert(o, id);
        Value::Object(id)
    }

    pub fn object(&self, id: ObjectId) -> &Object {
        &self.objects[id.index()]
    }

    /// A value's type, as an argument of a call.
    pub(crate) fn value_type(&mut self, v: Value) -> Result<TypeId> {
        match v {
            Value::Integer(_, t) => Ok(t),
            Value::Null => Ok(self.intern(Type::Builtin(Builtin::NullPtr))),
            Value::Object(o) => Ok(self.object(o).ty),
            Value::Address(_) => Err(EvalError::Unknown),
        }
    }

    /// A member of a constant of class type, by name: a derived class's
    /// hides its base's.
    pub(crate) fn member_value(&self, v: Value, name: &str) -> Option<Value> {
        let Value::Object(o) = v else {
            return None;
        };
        self.object(o)
            .fields
            .iter()
            .rev()
            .find(|(f, _)| &*self.entity(*f).name == name)
            .map(|(_, v)| *v)
    }

    /// A value as it initializes something of type `ty`: converted, or a
    /// class's constant built from it.
    pub(crate) fn convert_to(&mut self, v: Value, ty: TypeId) -> Result<Value> {
        let c = self.canonical(ty);
        let c = match *self.ty(c) {
            Type::LValueReference(i) | Type::RValueReference(i) => self.canonical(i),
            _ => c,
        };
        let u = self.unqualified(c);
        if self.record_of(u).is_none() {
            return Ok(self.converted(v, u));
        }
        match v {
            Value::Object(o) if self.object(o).ty == u => Ok(v),
            _ => self.construct(u, &[v]),
        }
    }

    /// The members a constant of a class holds: its bases', then its own
    /// non-static data members.
    fn object_fields(&mut self, def: EntityId) -> Result<Vec<EntityId>> {
        let mut out = vec![];
        for b in self.bases(def).iter() {
            let record = self.record_of(*b).ok_or(EvalError::Unknown)?;
            let base = self.definition(record).ok_or(EvalError::Unknown)?;
            self.instantiate_members(base);
            out.extend(self.object_fields(base)?);
        }
        for m in self.entity(def).children.clone() {
            if let EntityKind::Field(f) = &self.entity(m).kind {
                // An anonymous union or struct's members are not read.
                if self.entity(m).name.is_empty() || f.bit_width.is_some() {
                    return Err(EvalError::Unknown);
                }
                out.push(m);
            }
        }
        Ok(out)
    }

    fn field_type(&mut self, f: EntityId) -> Result<TypeId> {
        let EntityKind::Field(field) = &self.entity(f).kind else {
            return Err(EvalError::Unknown);
        };
        let ty = field.ty.clone();
        let ctx = self.context_of(f);
        Ok(self.resolve_type(&ty, &ctx))
    }

    /// A member's value when nothing initializes it: its default member
    /// initializer's, or zero.
    fn default_member(&mut self, f: EntityId) -> Result<Value> {
        let ty = self.field_type(f)?;
        let EntityKind::Field(field) = &self.entity(f).kind else {
            return Err(EvalError::Unknown);
        };
        match field.default.clone() {
            Some(tokens) => {
                // Default member initializers are evaluated in a complete-class
                // context ([class.mem.general]/7), so look up in the enclosing
                // record rather than stopping at the field's own position.
                let scope = self.entity(f).parent.unwrap_or(f);
                let ctx = Context::new(scope, self.env_of(f));
                self.initialize(ty, tokens, &ctx)
            }
            None => self.zero(ty),
        }
    }

    /// The value something of type `ty` is zero-initialized to.
    fn zero(&mut self, ty: TypeId) -> Result<Value> {
        let c = self.canonical(ty);
        let u = self.unqualified(c);
        match *self.ty(u) {
            Type::Builtin(_) | Type::Enum(_) => return Ok(Value::Integer(0, u)),
            Type::Pointer(_) | Type::MemberPointer { .. } => return Ok(Value::Null),
            _ => {}
        }
        if self.record_of(u).is_some() {
            return self.construct(u, &[]);
        }
        if self.is_array(u) {
            return self.array_value(u, EntityId::UNIT, &[]);
        }
        Err(EvalError::Unknown)
    }

    /// Whether `ty` is an array of known size.
    pub(crate) fn is_array(&mut self, ty: TypeId) -> bool {
        let c = self.canonical(ty);
        let u = self.unqualified(c);
        matches!(self.ty(u), Type::ConstantArray { .. })
    }

    /// A constant array of type `ty` from `items`, its elements in order,
    /// each of the element type, the rest zero: `size_{sizes...}`. Its
    /// elements are an object's fields, indexed by position, each tagged
    /// with `member`, the array.
    fn array_value(&mut self, ty: TypeId, member: EntityId, items: &[Value]) -> Result<Value> {
        let c = self.canonical(ty);
        let u = self.unqualified(c);
        let Type::ConstantArray { element, size } = *self.ty(u) else {
            return Err(EvalError::Unknown);
        };
        if items.len() as u64 > size {
            return Err(EvalError::Unknown);
        }
        let mut out = vec![];
        for i in 0..size as usize {
            let v = match items.get(i) {
                Some(v) => self.convert_to(*v, element)?,
                None => self.zero(element)?,
            };
            out.push((member, v));
        }
        Ok(self.object_value(Object {
            ty: u,
            fields: Rc::from(out),
        }))
    }

    /// The value an initializer gives something of type `ty`: the tokens
    /// inside `(...)` or `{...}`, or after `=`.
    pub(crate) fn initialize(
        &mut self,
        ty: TypeId,
        tokens: Tokens,
        ctx: &Context,
    ) -> Result<Value> {
        let before = tokens
            .start
            .checked_sub(1)
            .map(|i| self.tokens[i].text.clone());
        let listed = matches!(before.as_deref(), Some("(" | "{"));
        let inner = if listed {
            Some(tokens.clone())
        } else if !tokens.is_empty()
            && self.tokens[tokens.start].is("{")
            && self.tokens[tokens.end - 1].is("}")
        {
            Some(tokens.start + 1..tokens.end - 1)
        } else {
            None
        };
        let Some(inner) = inner else {
            let v = self.evaluate(tokens, ctx)?;
            return self.convert_to(v, ty);
        };
        let values = self.evaluate_list(inner, ctx, Rc::default())?;
        let c = self.canonical(ty);
        let u = self.unqualified(c);
        if self.record_of(u).is_some() {
            return self.construct(u, &values);
        }
        if self.is_array(u) {
            return self.array_value(u, EntityId::UNIT, &values);
        }
        match values.as_slice() {
            [] => self.zero(u),
            [v] => self.convert_to(*v, u),
            _ => Err(EvalError::Unknown),
        }
    }

    /// The values of a list's elements, separated by commas, read where
    /// `ctx` is with `locals`.
    pub(crate) fn evaluate_list(
        &mut self,
        range: Tokens,
        ctx: &Context,
        locals: Rc<Vec<(Rc<str>, Value)>>,
    ) -> Result<Vec<Value>> {
        let mut e = Evaluator {
            sema: self,
            pos: range.start,
            end: range.end,
            ctx: ctx.clone(),
            locals,
            dry: false,
            this: None,
        };
        // Pack expansions, `s{sizes...}`, give their elements.
        e.items(range.start, range.end)
    }

    /// A constant of class type built from arguments: by the constructor
    /// overload resolution picks when the class declares any, else member
    /// by member.
    pub(crate) fn construct(&mut self, ty: TypeId, args: &[Value]) -> Result<Value> {
        let c = self.canonical(ty);
        let c = self.unqualified(c);
        if self.is_dependent(c) {
            return Err(EvalError::Dependent);
        }
        let record = self.record_of(c).ok_or(EvalError::Unknown)?;
        let def = self.definition(record).ok_or(EvalError::Unknown)?;
        self.instantiate_members(def);
        // A copy.
        if let [Value::Object(o)] = args
            && self.object(*o).ty == c
        {
            return Ok(args[0]);
        }
        let mut constructors = self.declared_constructor_functions(def);
        // Those `using Base::Base;` inherits, but those taking an object
        // of a base, which the class's own copy or move takes.
        for (f, _) in self.inherited_constructors(def) {
            if !self.inherited_copies(f, def) {
                constructors.push(f);
            }
        }
        if constructors.is_empty() {
            return self.aggregate(c, def, args);
        }
        let mut typed = vec![];
        for v in args {
            typed.push((self.value_type(*v)?, Category::PRValue));
        }
        let (f, _, env) = self.choose_with_env(&constructors, None, &typed)?;
        if self.calls >= super::interpreter::DEPTH {
            return Err(EvalError::Unknown);
        }
        self.calls += 1;
        let owner = self.entity(f).parent.and_then(|p| self.definition(p));
        let v = match owner {
            Some(owner) if owner != def => self.run_inherited(c, def, f, env, args),
            _ => self.run_constructor(c, def, f, env, args),
        };
        self.calls -= 1;
        v
    }

    /// Runs constructor `f`, which class `def` (of type `c`) inherits:
    /// the direct base it comes through built by it (inheriting it in
    /// turn when that base does), the other bases by their default
    /// constructors, the class's own members from their default member
    /// initializers.
    fn run_inherited(
        &mut self,
        c: TypeId,
        def: EntityId,
        f: EntityId,
        env: Option<Rc<super::Env>>,
        args: &[Value],
    ) -> Result<Value> {
        let via = self
            .inherited_constructors(def)
            .into_iter()
            .find(|(g, _)| *g == f)
            .map(|(_, via)| via)
            .ok_or(EvalError::Unknown)?;
        let owner = self
            .entity(f)
            .parent
            .and_then(|p| self.definition(p))
            .ok_or(EvalError::Unknown)?;
        let mut out = vec![];
        for b in self.bases(def).iter().copied().collect::<Vec<_>>() {
            let record = self.record_of(b).ok_or(EvalError::Unknown)?;
            let base = self.definition(record).ok_or(EvalError::Unknown)?;
            let base_ty = self.intern(Type::Record(record_first(self, base)));
            let made = if base != via {
                self.construct(b, &[])?
            } else if owner == via {
                self.run_constructor(base_ty, base, f, env.clone(), args)?
            } else {
                self.run_inherited(base_ty, base, f, env.clone(), args)?
            };
            let Value::Object(o) = made else {
                return Err(EvalError::Unknown);
            };
            out.extend(self.object(o).fields.iter().copied());
        }
        let all = self.object_fields(def)?;
        for m in all.into_iter().skip(out.len()) {
            let v = self.default_member(m)?;
            out.push((m, v));
        }
        Ok(self.object_value(Object {
            ty: c,
            fields: Rc::from(out),
        }))
    }

    /// An aggregate's constant: its members from the arguments in order,
    /// the rest from their default member initializers.
    fn aggregate(&mut self, c: TypeId, def: EntityId, args: &[Value]) -> Result<Value> {
        let fields = self.object_fields(def)?;
        if !args.is_empty() && !self.bases(def).is_empty() {
            return Err(EvalError::Unknown);
        }
        let mut out = vec![];
        let mut next = 0;
        for f in fields.iter() {
            let v = match args.get(next) {
                Some(v) => {
                    let ft = self.field_type(*f)?;
                    let fc = self.canonical(ft);
                    let fu = self.unqualified(fc);
                    match *self.ty(fu) {
                        // An array member's elements, its braces elided:
                        // `std::array<size_t, 3>{4, 5, 6}`.
                        Type::ConstantArray { size, .. } if !matches!(v, Value::Object(o) if self.object(*o).ty == fu) =>
                        {
                            let end = args.len().min(next + size as usize);
                            let items = args[next..end].to_vec();
                            next = end;
                            self.array_value(ft, *f, &items)?
                        }
                        _ => {
                            next += 1;
                            self.convert_to(*v, ft)?
                        }
                    }
                }
                None => self.default_member(*f)?,
            };
            out.push((*f, v));
        }
        if next < args.len() {
            return Err(EvalError::Unknown);
        }
        Ok(self.object_value(Object {
            ty: c,
            fields: Rc::from(out),
        }))
    }

    /// Runs constructor `f` of class `c`: its member initializers, the
    /// default member initializers of the members they leave, then its
    /// body with the members as locals.
    fn run_constructor(
        &mut self,
        c: TypeId,
        def: EntityId,
        f: EntityId,
        env: Option<Rc<super::Env>>,
        args: &[Value],
    ) -> Result<Value> {
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return Err(EvalError::Unknown);
        };
        let body = match func.definition {
            Definition::Body(body) => body,
            Definition::Default | Definition::None if args.is_empty() => {
                return self.aggregate(c, def, &[]);
            }
            _ => return Err(EvalError::Unknown),
        };
        let TypeName::Function(ft) = &*func.ty else {
            return Err(EvalError::Unknown);
        };
        let ctx = Context::new(f, env);
        let parameters = Rc::new(self.bind_parameters(ft, args, &ctx)?);
        let fields = self.object_fields(def)?;
        let mut values: Vec<Option<Value>> = vec![None; fields.len()];
        let mut pos = body.start;
        if self.tokens[pos].is(":") {
            pos += 1;
            loop {
                let open = self.initializer_open(pos, body.end)?;
                let close = self.matching_bracket(open)?;
                let list = self.evaluate_list(open + 1..close, &ctx, parameters.clone())?;
                let name = self.tokens[open - 1].text.clone();
                let own = fields.iter().position(|m| {
                    self.entity(*m).name == name && self.entity(*m).parent == Some(def)
                });
                if let Some(k) = own
                    && open == pos + 1
                {
                    let ft = self.field_type(fields[k])?;
                    let v = match list.as_slice() {
                        _ if self.is_array(ft) => self.array_value(ft, fields[k], &list)?,
                        [] => self.zero(ft)?,
                        [v] => self.convert_to(*v, ft)?,
                        _ if self.record_of(ft).is_some() => self.construct(ft, &list)?,
                        _ => return Err(EvalError::Unknown),
                    };
                    values[k] = Some(v);
                } else if *name == *self.entity(def).name
                    || self.entity(record_first(self, def)).name == name
                {
                    // A delegating constructor.
                    return self.construct(c, &list);
                } else {
                    // A base's initializer.
                    return Err(EvalError::Unknown);
                }
                pos = close + 1;
                if self.tokens[pos].is(",") {
                    pos += 1;
                    continue;
                }
                break;
            }
        }
        if !self.tokens[pos].is("{") {
            return Err(EvalError::Unknown);
        }
        let mut out = vec![];
        for (k, m) in fields.iter().enumerate() {
            let v = match values[k] {
                Some(v) => v,
                None => self.default_member(*m)?,
            };
            out.push((*m, v));
        }
        let close = body.end - 1;
        if close > pos + 1 {
            let mut locals: Vec<(Rc<str>, Value)> = out
                .iter()
                .map(|(m, v)| (self.entity(*m).name.clone(), *v))
                .collect();
            let count = locals.len();
            locals.extend(parameters.iter().cloned());
            let after = self.run_block_with(ctx, locals, pos, close)?;
            for (k, (_, v)) in after.iter().take(count).enumerate() {
                out[k].1 = *v;
            }
        }
        Ok(self.object_value(Object {
            ty: c,
            fields: Rc::from(out),
        }))
    }

    /// The `(` or `{` of the member initializer that begins at `pos`.
    fn initializer_open(&self, pos: usize, end: usize) -> Result<usize> {
        let mut angle = 0i32;
        for (i, token) in self.tokens.iter().enumerate().take(end).skip(pos) {
            match &*token.text {
                "<" => angle += 1,
                ">" => angle -= 1,
                ">>" => angle -= 2,
                "(" | "{" if angle <= 0 => return Ok(i),
                _ => {}
            }
        }
        Err(EvalError::Unknown)
    }

    fn matching_bracket(&self, open: usize) -> Result<usize> {
        let mut depth = 0i32;
        for (i, token) in self.tokens.iter().enumerate().skip(open) {
            match &*token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(i);
                    }
                }
                _ => {}
            }
        }
        Err(EvalError::Unknown)
    }
}

/// A class's first declaration, whose name an instance's is not.
fn record_first(sema: &Sema, def: EntityId) -> EntityId {
    sema.record(def).map_or(def, |r| r.first)
}
