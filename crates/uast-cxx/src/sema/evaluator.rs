use std::rc::Rc;

use super::{
    Arg, Builtin, Context, EntityKind, EvalError, FoldOperator, Found, Sema, Type, TypeId, Value,
};
use crate::Parser;
use crate::TokenKind;
use crate::syntax::{
    BinaryOperator, Name, NamePart, Operator, TemplateArgument, Tokens, TypeName, UnqualifiedName,
};

type Result<T> = std::result::Result<T, EvalError>;

/// Evaluates one constant expression's tokens, by precedence climbing.
pub struct Evaluator<'s> {
    pub sema: &'s mut Sema,
    pub pos: usize,
    pub end: usize,
    pub ctx: Context,
    /// A constant function's parameters and locals, by name, the latest
    /// last.
    pub locals: Rc<Vec<(Rc<str>, Value)>>,
    /// Reading an operand that is not evaluated (`c ? a : b`'s other
    /// branch): names and calls give no value and run nothing.
    pub dry: bool,
    /// The object a member function runs on, its members among the
    /// locals.
    pub this: Option<Value>,
}

impl Evaluator<'_> {
    pub(crate) fn text(&self, n: usize) -> &str {
        if self.pos + n < self.end {
            &self.sema.tokens[self.pos + n].text
        } else {
            ""
        }
    }

    pub(crate) fn at(&self, t: &str) -> bool {
        self.text(0) == t
    }

    pub(crate) fn eat(&mut self, t: &str) -> bool {
        if self.at(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    pub(crate) fn expect(&mut self, t: &str) -> Result<()> {
        if self.eat(t) {
            Ok(())
        } else {
            Err(EvalError::Unknown)
        }
    }

    fn int(&mut self) -> TypeId {
        self.sema.intern(Type::Builtin(Builtin::Int))
    }

    fn boolean(&mut self, b: bool) -> Value {
        let t = self.sema.intern(Type::Builtin(Builtin::Bool));
        Value::Integer(b as i128, t)
    }

    pub fn expression(&mut self) -> Result<Value> {
        let v = self.conditional()?;
        // A comma expression's value is its last.
        if self.eat(",") {
            return self.expression();
        }
        Ok(v)
    }

    fn conditional(&mut self) -> Result<Value> {
        let c = self.binary(0)?;
        if self.eat("?") {
            // Only the branch chosen is evaluated: `n <= 1 ? 1 : n * f(n - 1)`.
            let truth = c.integer().ok_or(EvalError::Unknown)? != 0;
            if truth {
                let a = self.conditional()?;
                self.expect(":")?;
                self.pass(&|e| e.conditional(), &|t| matches!(t, "," | ";" | ":"));
                return Ok(a);
            }
            self.pass(&|e| e.conditional(), &|t| t == ":");
            self.expect(":")?;
            return self.conditional();
        }
        Ok(c)
    }

    /// Moves past an operand that is not evaluated: read as one, giving
    /// no values, or else up to a token that `stops`.
    fn pass(&mut self, read: &dyn Fn(&mut Self) -> Result<Value>, stops: &dyn Fn(&str) -> bool) {
        let start = self.pos;
        let dry = std::mem::replace(&mut self.dry, true);
        let r = read(self);
        self.dry = dry;
        if r.is_err() {
            self.pos = start;
            self.skip_operand(stops);
        }
    }

    /// Moves past an operand that is not evaluated, up to (not taking) a
    /// token outside brackets that `stops`, or a closing bracket.
    fn skip_operand(&mut self, stops: &dyn Fn(&str) -> bool) {
        let mut depth = 0i32;
        let mut questions = 0;
        while self.pos < self.end {
            let t = self.text(0).to_string();
            match t.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
                _ if depth == 0 => {
                    if t == ":" && questions > 0 {
                        questions -= 1;
                    } else if stops(&t) {
                        return;
                    } else if t == "?" {
                        questions += 1;
                    }
                }
                _ => {}
            }
            self.pos += 1;
        }
    }

    fn binary(&mut self, min: u8) -> Result<Value> {
        let mut left = self.unary()?;
        while let Some(op) = BinaryOperator::from_token(self.text(0)) {
            let p = op.precedence();
            if p <= min {
                break;
            }
            self.pos += 1;
            let logical = op.is_logical();
            let left_value = left;
            if logical {
                left = self.contextual_bool(left)?;
            }
            // `&&` and `||` evaluate their right operand only when it
            // decides. An `operator&&` that takes the operands is a call
            // this does not run: no value then.
            if logical
                && let Some(l) = left.integer()
                && ((op == BinaryOperator::LogicalAnd) == (l == 0))
            {
                let start = self.pos;
                self.pass(&|e| e.binary(p), &|t| {
                    matches!(t, "?" | ":" | "," | ";")
                        || BinaryOperator::from_token(t).is_some_and(|q| q.precedence() <= p)
                });
                if !self.dry {
                    let ctx = self.ctx.clone();
                    let right_type = self.sema.expression_type(start..self.pos, &ctx).ok();
                    let types = [self.value_class(left_value), right_type.map(|t| t.0)];
                    if self.logical_overload(op.operator(), &types) {
                        return Err(EvalError::Unknown);
                    }
                }
                left = self.boolean(op == BinaryOperator::LogicalOr);
                continue;
            }
            let mut right = self.binary(p)?;
            if logical {
                let types = [self.value_class(left_value), self.value_class(right)];
                if !self.dry && self.logical_overload(op.operator(), &types) {
                    return Err(EvalError::Unknown);
                }
                right = self.contextual_bool(right)?;
            }
            left = self.apply(op, left, right)?;
        }
        Ok(left)
    }

    /// The type of a value, for an operator's lookup.
    fn value_class(&self, v: Value) -> Option<TypeId> {
        match v {
            Value::Object(o) => Some(self.sema.object(o).ty),
            Value::Integer(_, t) => Some(t),
            _ => None,
        }
    }

    /// Whether an `operator&&`, `operator||` or `operator!` takes
    /// operands of these types, one of them a class: one of the first
    /// class's own, or one lookup or argument-dependent lookup finds,
    /// viable for them.
    fn logical_overload(&mut self, op: Operator, types: &[Option<TypeId>]) -> bool {
        let class = |s: &mut Sema, t: TypeId| {
            let c = s.canonical(t);
            let c = s.unqualified(c);
            s.record_of(c)
        };
        if !types
            .iter()
            .flatten()
            .any(|t| class(self.sema, *t).is_some())
        {
            return false;
        }
        let Some(typed) = types
            .iter()
            .map(|t| t.map(|t| (t, super::Category::PRValue)))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let name = op.function_name();
        let functions = |s: &mut Sema, found: Vec<super::EntityId>| {
            let mut out = vec![];
            for f in found {
                for f in s.follow(f) {
                    if matches!(s.entity(f).kind, EntityKind::Function(_)) && !out.contains(&f) {
                        out.push(f);
                    }
                }
            }
            out
        };
        if let Some(r) = class(self.sema, typed[0].0)
            && let Some(def) = self.sema.definition(r)
        {
            let found = self.sema.lookup_member(def, name);
            let members = functions(self.sema, found);
            if !members.is_empty() && self.sema.call(&members, None, &typed[1..]).is_ok() {
                return true;
            }
        }
        let found = self.sema.lookup(name, self.ctx.scope);
        let mut candidates = functions(self.sema, found);
        for f in self.sema.adl(name, &typed, None, None) {
            if !candidates.contains(&f) {
                candidates.push(f);
            }
        }
        !candidates.is_empty() && self.sema.call(&candidates, None, &typed).is_ok()
    }

    /// A class object as `&&`, `||` and `!` read it: by its class's
    /// conversion to `bool` (`std::is_same<A, B>()`). Another value as
    /// it is.
    fn contextual_bool(&mut self, v: Value) -> Result<Value> {
        let Value::Object(o) = v else {
            return Ok(v);
        };
        if self.dry {
            return Ok(v);
        }
        let ty = self.sema.object(o).ty;
        let bool_t = self.sema.intern(Type::Builtin(Builtin::Bool));
        let (f, _) = self
            .sema
            .conversion_function(ty, super::Category::PRValue, bool_t)
            .ok_or(EvalError::Unknown)?;
        self.sema.call_function(&[f], None, &[], Some(v))
    }

    /// The type both operands of an arithmetic operator convert to.
    fn common(&mut self, a: TypeId, b: TypeId) -> TypeId {
        let rank = |s: &mut Sema, t: TypeId| -> (u64, bool) {
            let c = s.canonical(t);
            match *s.ty(c) {
                Type::Builtin(b) if b.is_integer() => {
                    let size = b.size_align().0.max(4);
                    (size, !b.is_signed() && b.size_align().0 >= 4)
                }
                Type::Enum(e) => {
                    // Only an enumeration with a written underlying type
                    // promotes to it; one without converts to `int`, as
                    // its enumerators do inside it.
                    let def = s.definition(e).unwrap_or(e);
                    let written = matches!(&s.entity(def).kind,
                        EntityKind::Enumeration(en) if en.underlying.is_some());
                    if !written {
                        return (4, false);
                    }
                    let u = s.enum_underlying(e);
                    match *s.ty(u) {
                        Type::Builtin(b) => (b.size_align().0.max(4), !b.is_signed()),
                        _ => (4, false),
                    }
                }
                _ => (4, false),
            }
        };
        let (sa, ua) = rank(self.sema, a);
        let (sb, ub) = rank(self.sema, b);
        let size = sa.max(sb);
        let unsigned = (sa == size && ua) || (sb == size && ub);
        let b = match (size, unsigned) {
            (4, false) => Builtin::Int,
            (4, true) => Builtin::UnsignedInt,
            (8, false) => Builtin::Long,
            (8, true) => Builtin::UnsignedLong,
            (_, false) => Builtin::Int128,
            (_, true) => Builtin::UnsignedInt128,
        };
        self.sema.intern(Type::Builtin(b))
    }

    fn apply(&mut self, op: BinaryOperator, a: Value, b: Value) -> Result<Value> {
        use BinaryOperator as B;
        let (Value::Integer(x, ta), Value::Integer(y, tb)) = (a, b) else {
            return match op {
                B::Eq => Ok(self.boolean(a == b)),
                B::Ne => Ok(self.boolean(a != b)),
                _ => Err(EvalError::Unknown),
            };
        };
        match op {
            B::LogicalAnd => return Ok(self.boolean(x != 0 && y != 0)),
            B::LogicalOr => return Ok(self.boolean(x != 0 || y != 0)),
            B::Shl | B::Shr => {
                let t = self.common(ta, ta);
                let v = if op == B::Shl {
                    x.checked_shl(y as u32).unwrap_or(0)
                } else {
                    x >> (y as u32).min(127)
                };
                let v = super::instantiate::convert_value(self.sema, v, t);
                return Ok(Value::Integer(v, t));
            }
            _ => {}
        }
        let t = self.common(ta, tb);
        let x = super::instantiate::convert_value(self.sema, x, t);
        let y = super::instantiate::convert_value(self.sema, y, t);
        let v = match op {
            B::Add => x.wrapping_add(y),
            B::Sub => x.wrapping_sub(y),
            B::Mul => x.wrapping_mul(y),
            B::Div => x.checked_div(y).ok_or(EvalError::Unknown)?,
            B::Rem => x.checked_rem(y).ok_or(EvalError::Unknown)?,
            B::BitAnd => x & y,
            B::BitOr => x | y,
            B::BitXor => x ^ y,
            B::Eq => return Ok(self.boolean(x == y)),
            B::Ne => return Ok(self.boolean(x != y)),
            B::Lt => return Ok(self.boolean(x < y)),
            B::Le => return Ok(self.boolean(x <= y)),
            B::Gt => return Ok(self.boolean(x > y)),
            B::Ge => return Ok(self.boolean(x >= y)),
            // `<=>` gives a class object, and `.*` and `->*` a member;
            // the rest are applied above.
            B::ThreeWay | B::PtrMemDot | B::PtrMemArrow => return Err(EvalError::Unknown),
            B::LogicalAnd | B::LogicalOr | B::Shl | B::Shr => return Err(EvalError::Unknown),
        };
        let v = super::instantiate::convert_value(self.sema, v, t);
        Ok(Value::Integer(v, t))
    }

    fn unary(&mut self) -> Result<Value> {
        match self.text(0) {
            "__extension__" => {
                self.pos += 1;
                self.unary()
            }
            "!" => {
                self.pos += 1;
                let v = self.unary()?;
                if !self.dry && self.logical_overload(Operator::Exclaim, &[self.value_class(v)]) {
                    return Err(EvalError::Unknown);
                }
                let v = self.contextual_bool(v)?;
                let truth = v.integer().ok_or(EvalError::Unknown)? != 0;
                Ok(self.boolean(!truth))
            }
            "~" => {
                self.pos += 1;
                let Value::Integer(v, t) = self.unary()? else {
                    return Err(EvalError::Unknown);
                };
                let t = self.common(t, t);
                let v = super::instantiate::convert_value(self.sema, !v, t);
                Ok(Value::Integer(v, t))
            }
            "-" => {
                self.pos += 1;
                let Value::Integer(v, t) = self.unary()? else {
                    return Err(EvalError::Unknown);
                };
                let t = self.common(t, t);
                let v = super::instantiate::convert_value(self.sema, v.wrapping_neg(), t);
                Ok(Value::Integer(v, t))
            }
            "+" => {
                self.pos += 1;
                self.unary()
            }
            "sizeof" | "alignof" | "__alignof__" | "__alignof" | "_Alignof" => {
                let size = self.at("sizeof");
                self.pos += 1;
                if self.eat("...") {
                    // sizeof...(Ts)
                    self.expect("(")?;
                    let name = self.text(0).to_string();
                    self.pos += 1;
                    self.expect(")")?;
                    let found = self.sema.lookup(&name, self.ctx.scope);
                    let Some(&e) = found.first() else {
                        return Err(EvalError::Unknown);
                    };
                    return match self.ctx.env.as_ref().and_then(|env| env.get(e)) {
                        Some(Arg::Pack(items)) => {
                            let n = items.len() as i128;
                            let t = self.sema.intern(Type::Builtin(Builtin::UnsignedLong));
                            Ok(Value::Integer(n, t))
                        }
                        _ => Err(EvalError::Dependent),
                    };
                }
                let ty = if self.at("(") {
                    let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
                    let inner = self.pos + 1..close;
                    let ty = Parser::type_in(&self.sema.tokens, inner.clone());
                    match ty {
                        Some(t) if self.names_a_type(&t) => {
                            self.pos = close + 1;
                            self.sema.resolve_type(&t, &self.ctx.clone())
                        }
                        _ => {
                            self.pos = close + 1;
                            match self.type_of_expression(inner.clone()) {
                                Ok(t) => t,
                                // An expression of a constant function's
                                // locals: the type of its value.
                                Err(_) if !self.locals.is_empty() => {
                                    let v = self.sub(inner)?;
                                    self.sema.value_type(v)?
                                }
                                Err(e) => return Err(e),
                            }
                        }
                    }
                } else {
                    let start = self.pos;
                    self.unary()?;
                    self.type_of_expression(start..self.pos)?
                };
                if self.sema.is_dependent(ty) {
                    return Err(EvalError::Dependent);
                }
                let (s, a) = self.sema.size_align(ty).ok_or(EvalError::Unknown)?;
                let t = self.sema.intern(Type::Builtin(Builtin::UnsignedLong));
                Ok(Value::Integer(if size { s } else { a } as i128, t))
            }
            "(" => {
                // A C-style cast, or parentheses.
                let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
                let inner = self.pos + 1..close;
                if let Some(t) = Parser::type_in(&self.sema.tokens, inner.clone())
                    && self.names_a_type(&t)
                    && close + 1 < self.end
                    && !matches!(
                        &*self.sema.tokens[close + 1].text,
                        ")" | "," | "/" | "?" | ":" | "|" | "<" | ">" | "=="
                    )
                {
                    self.pos = close + 1;
                    let ty = self.sema.resolve_type(&t, &self.ctx.clone());
                    let v = self.unary()?;
                    return self.cast(v, ty);
                }
                // A function's name in parentheses, called: `(std::min)(a, b)`,
                // written so that no macro of its name expands.
                if close + 1 < self.end
                    && self.sema.tokens[close + 1].is("(")
                    && !self.dry
                    && !self.names_local(inner.start)
                {
                    let back = self.pos;
                    self.pos = inner.start;
                    if let Ok(name) = self.read_name()
                        && self.pos == close
                    {
                        let ctx = self.ctx.clone();
                        if let Some((Found::Entity(e), _)) = self.sema.resolve_name(&name, &ctx)
                            && matches!(self.sema.entity(e).kind, EntityKind::Function(_))
                        {
                            self.pos = close + 1;
                            let v = self.call(&name, e)?;
                            return self.postfix(v);
                        }
                    }
                    self.pos = back;
                }
                let ctx = self.ctx.clone();
                if let Some(f) = self.sema.fold_in(inner, &ctx) {
                    self.pos = close + 1;
                    let v = self.fold(f)?;
                    return self.postfix(v);
                }
                self.pos += 1;
                let v = self.expression()?;
                self.expect(")")?;
                self.postfix(v)
            }
            _ => {
                let v = self.primary()?;
                self.postfix(v)
            }
        }
    }

    /// A fold expression's value.
    fn fold(&mut self, f: super::Fold) -> Result<Value> {
        let ctx = self.ctx.clone();
        let mut items = vec![];
        for env in self.sema.expansion_envs(f.pattern.clone(), &ctx)? {
            let c = Context::new(ctx.scope, Some(env));
            items.push(self.sema.evaluate(f.pattern.clone(), &c)?);
        }
        if let Some(init) = f.init {
            let v = self.sema.evaluate(init, &ctx)?;
            if f.right {
                items.push(v);
            } else {
                items.insert(0, v);
            }
        }
        if items.is_empty() {
            return match f.op {
                FoldOperator::Binary(BinaryOperator::LogicalAnd) => Ok(self.boolean(true)),
                FoldOperator::Binary(BinaryOperator::LogicalOr) => Ok(self.boolean(false)),
                _ => Err(EvalError::Unknown),
            };
        }
        if f.right {
            let mut acc = items.pop().expect("an item");
            while let Some(x) = items.pop() {
                acc = self.fold_step(f.op, x, acc)?;
            }
            Ok(acc)
        } else {
            let mut it = items.into_iter();
            let mut acc = it.next().expect("an item");
            for x in it {
                acc = self.fold_step(f.op, acc, x)?;
            }
            Ok(acc)
        }
    }

    /// `a op b` for one step of a fold. An assignment assigns to an
    /// object, which a constant's value is not.
    fn fold_step(&mut self, op: FoldOperator, a: Value, b: Value) -> Result<Value> {
        match op {
            FoldOperator::Comma => Ok(b),
            FoldOperator::Binary(op) => self.apply(op, a, b),
            FoldOperator::Assign(_) => Err(EvalError::Unknown),
        }
    }

    fn postfix(&mut self, mut v: Value) -> Result<Value> {
        while !self.dry {
            if self.at("[") {
                let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
                let index = self.sub(self.pos + 1..close)?;
                self.pos = close + 1;
                let Value::Object(o) = v else {
                    return Err(EvalError::Unknown);
                };
                // A class's subscript operator: `kStaticSizes[N]`.
                let ty = self.sema.object(o).ty;
                if self.sema.record_of(ty).is_some() {
                    let candidates =
                        self.member_functions(ty, Operator::Subscript.function_name())?;
                    v = self
                        .sema
                        .call_function(&candidates, None, &[index], Some(v))?;
                    continue;
                }
                // An array's element: `items[0]`.
                let i = index.integer().ok_or(EvalError::Unknown)?;
                let fields = self.sema.object(o).fields.clone();
                v = usize::try_from(i)
                    .ok()
                    .and_then(|i| fields.get(i))
                    .map(|(_, v)| *v)
                    .ok_or(EvalError::Unknown)?;
            } else if self.at("(") && matches!(v, Value::Object(_)) {
                // A constant of class type called: `Less()(a, b)`, its
                // call operator.
                let Value::Object(o) = v else { unreachable!() };
                let ty = self.sema.object(o).ty;
                let candidates = self.member_functions(ty, Operator::Call.function_name())?;
                let values = self.list()?;
                v = self
                    .sema
                    .call_function(&candidates, None, &values, Some(v))?;
            } else if self.at(".") {
                // A member of a constant of class type: `r.first`,
                // `r.Size()`.
                let Value::Object(o) = v else {
                    return Err(EvalError::Unknown);
                };
                self.pos += 1;
                // `x.template Size<N>()`: a member template's arguments.
                let template = self.eat("template");
                if self.pos >= self.end || self.sema.tokens[self.pos].kind != TokenKind::Identifier
                {
                    return Err(EvalError::Unknown);
                }
                let name = self.sema.tokens[self.pos].text.to_string();
                self.pos += 1;
                // A member template's arguments, after `template` or when
                // the class names a template by the name.
                let ty = self.sema.object(o).ty;
                let explicit = if self.at("<")
                    && (template || {
                        let found = self.member_functions(ty, &name).unwrap_or_default();
                        found.iter().any(|f| self.sema.parameters_of(*f).is_some())
                    }) {
                    let written = self.template_arguments()?;
                    let ctx = self.ctx.clone();
                    Some(self.sema.resolve_arguments(&written, &ctx))
                } else {
                    None
                };
                if !self.at("(") {
                    v = self.sema.member_value(v, &name).ok_or(EvalError::Unknown)?;
                    continue;
                }
                let candidates = self.member_functions(ty, &name)?;
                let values = self.list()?;
                v = self
                    .sema
                    .call_function(&candidates, explicit.as_deref(), &values, Some(v))?;
            } else {
                break;
            }
        }
        Ok(v)
    }

    /// The member functions named `name` of class type `ty`.
    fn member_functions(&mut self, ty: TypeId, name: &str) -> Result<Vec<super::EntityId>> {
        let record = self.sema.record_of(ty).ok_or(EvalError::Unknown)?;
        let def = self.sema.definition(record).ok_or(EvalError::Unknown)?;
        let candidates: Vec<super::EntityId> = self
            .sema
            .lookup_in(def, name)
            .into_iter()
            .filter(|f| matches!(self.sema.entity(*f).kind, EntityKind::Function(_)))
            .collect();
        if candidates.is_empty() {
            return Err(EvalError::Unknown);
        }
        Ok(candidates)
    }

    /// The type of an expression whose type `sizeof` asks.
    fn type_of_expression(&mut self, tokens: Tokens) -> Result<TypeId> {
        let ctx = self.ctx.clone();
        let (t, _) = self.sema.expression_type(tokens, &ctx)?;
        Ok(t)
    }

    /// Whether a type read from tokens names a type here, rather than
    /// being a value's name taken for one.
    pub(crate) fn names_a_type(&mut self, t: &TypeName) -> bool {
        match t {
            TypeName::Named(n) => {
                let ctx = self.ctx.clone();
                match self.sema.resolve_name(n, &ctx) {
                    Some((Found::Type(_), _)) => true,
                    Some((Found::Entity(e), _)) => {
                        matches!(
                            self.sema.entity(e).kind,
                            EntityKind::Record(_)
                                | EntityKind::Enumeration(_)
                                | EntityKind::Alias(_)
                        ) || matches!(&self.sema.entity(e).kind,
                        EntityKind::TemplateParameter(p) if p.kind == super::ParameterKind::Type)
                    }
                    None => false,
                }
            }
            TypeName::Qualified(_, i) => self.names_a_type(i),
            // `T&&...`: a pack expansion of a type.
            TypeName::Pointer(i)
            | TypeName::LvalueReference(i)
            | TypeName::RvalueReference(i)
            | TypeName::Pack(i) => self.names_a_type(i),
            TypeName::Builtin(_) => true,
            TypeName::Elaborated(..)
            | TypeName::Transform(..)
            | TypeName::Decltype(_)
            | TypeName::Resolved(_) => true,
            // `int (&)()`, `char[4]`: a declarator of a type. A function
            // type's parameters are types too: `long(x)` of a variable
            // `x` is a cast.
            TypeName::Function(f) => {
                self.names_a_type(&f.result)
                    && f.parameters.iter().all(|p| {
                        let ty = match &p.ty {
                            TypeName::Pack(inner) => inner.as_ref(),
                            ty => ty,
                        };
                        self.names_a_type(ty)
                    })
            }
            TypeName::Array(e, _) => self.names_a_type(e),
            TypeName::MemberPointer(..) => true,
            _ => false,
        }
    }

    /// The index of the bracket closing the one at `open`.
    pub(crate) fn matching(&self, open: usize) -> Option<usize> {
        let mut depth = 0;
        for (i, token) in self
            .sema
            .tokens
            .iter()
            .enumerate()
            .take(self.end)
            .skip(open)
        {
            match &*token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        None
    }

    pub(crate) fn cast(&mut self, v: Value, ty: TypeId) -> Result<Value> {
        if self.sema.is_dependent(ty) {
            return Err(EvalError::Dependent);
        }
        match v {
            Value::Integer(i, _) => {
                let i = super::instantiate::convert_value(self.sema, i, ty);
                Ok(Value::Integer(i, ty))
            }
            v => Ok(v),
        }
    }

    fn primary(&mut self) -> Result<Value> {
        if self.pos >= self.end {
            return Err(EvalError::Unknown);
        }
        let token = self.sema.tokens[self.pos].clone();
        match token.kind {
            TokenKind::Number => {
                self.pos += 1;
                let (v, b) = number(&token.text).ok_or(EvalError::Unknown)?;
                let t = self.sema.intern(Type::Builtin(b));
                return Ok(Value::Integer(v, t));
            }
            TokenKind::Character => {
                self.pos += 1;
                let v = character(&token.text).ok_or(EvalError::Unknown)?;
                let t = self.sema.intern(Type::Builtin(Builtin::Char));
                return Ok(Value::Integer(v, t));
            }
            // A narrow string literal's character: `"c"[0]`, as a
            // stringized macro argument is indexed.
            TokenKind::String if token.text.starts_with('"') || token.text.starts_with("u8") => {
                let mut bytes = vec![];
                // A `u8` piece makes the whole literal's elements char8_t.
                let mut utf8 = false;
                while self.pos < self.end && self.sema.tokens[self.pos].kind == TokenKind::String {
                    let text = &self.sema.tokens[self.pos].text;
                    let prefix = &text[..text.find('"').unwrap_or(0)];
                    match prefix.strip_suffix('R').unwrap_or(prefix) {
                        "" => {}
                        "u8" => utf8 = true,
                        _ => return Err(EvalError::Unknown),
                    }
                    bytes.extend(crate::string_literal::string_bytes(text));
                    self.pos += 1;
                }
                if !self.at("[") || self.dry {
                    return Err(EvalError::Unknown);
                }
                let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
                let index = self.sub(self.pos + 1..close)?;
                self.pos = close + 1;
                // The terminating NUL is the last element.
                bytes.push(0);
                let i = index.integer().ok_or(EvalError::Unknown)?;
                let b = usize::try_from(i)
                    .ok()
                    .and_then(|i| bytes.get(i))
                    .ok_or(EvalError::Unknown)?;
                if utf8 {
                    let t = self.sema.intern(Type::Builtin(Builtin::Char8));
                    return Ok(Value::Integer(i128::from(*b), t));
                }
                let t = self.sema.intern(Type::Builtin(Builtin::Char));
                return Ok(Value::Integer(i128::from(*b as i8), t));
            }
            _ => {}
        }
        match &*token.text {
            "true" | "false" => {
                self.pos += 1;
                Ok(self.boolean(&*token.text == "true"))
            }
            "nullptr" | "__null" => {
                self.pos += 1;
                Ok(Value::Null)
            }
            "static_cast" | "reinterpret_cast" | "const_cast" | "bit_cast" => {
                self.pos += 1;
                self.expect("<")?;
                let (close, next) = self.closing_angle(self.pos).ok_or(EvalError::Unknown)?;
                let t = Parser::type_in(&self.sema.tokens, self.pos..close)
                    .ok_or(EvalError::Unknown)?;
                self.pos = next;
                let ty = self.sema.resolve_type(&t, &self.ctx.clone());
                self.expect("(")?;
                let v = self.expression()?;
                self.expect(")")?;
                self.cast(v, ty)
            }
            "{" => {
                self.pos += 1;
                let v = self.expression()?;
                self.expect("}")?;
                Ok(v)
            }
            // A lambda called where it is written: `[]() { ... }()`.
            "[" => self.lambda_call(),
            "requires" => self.requires_expression(),
            "__builtin_offsetof" => self.offsetof(),
            // `decltype(e){}`, `decltype(e)(x)`: a value of the type.
            "decltype" if self.text(1) == "(" => {
                let close = self.matching(self.pos + 1).ok_or(EvalError::Unknown)?;
                if !matches!(
                    self.sema.tokens.get(close + 1).map(|t| &*t.text),
                    Some("(" | "{")
                ) {
                    return Err(EvalError::Unknown);
                }
                let t = Parser::type_in(&self.sema.tokens, self.pos..close + 1)
                    .ok_or(EvalError::Unknown)?;
                let ty = self.sema.resolve_type(&t, &self.ctx.clone());
                if self.sema.is_dependent(ty) {
                    return Err(EvalError::Dependent);
                }
                self.pos = close + 1;
                let values = self.list()?;
                if self.sema.record_of(ty).is_some() {
                    return self.sema.construct(ty, &values);
                }
                match values.as_slice() {
                    [] => {
                        let int = self.int();
                        self.cast(Value::Integer(0, int), ty)
                    }
                    [v] => self.cast(*v, ty),
                    _ => Err(EvalError::Unknown),
                }
            }
            // A functional cast to a built-in type: `bool(x)`, `int{}`.
            "bool" | "char" | "char8_t" | "char16_t" | "char32_t" | "wchar_t" | "short" | "int"
            | "long" | "signed" | "unsigned" | "float" | "double" | "__int128"
                if matches!(self.text(1), "(" | "{") =>
            {
                let t = Parser::type_in(&self.sema.tokens, self.pos..self.pos + 1)
                    .ok_or(EvalError::Unknown)?;
                let ty = self.sema.resolve_type(&t, &self.ctx.clone());
                self.pos += 1;
                let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
                let v = if close == self.pos + 1 {
                    let int = self.int();
                    Value::Integer(0, int)
                } else {
                    self.pos += 1;
                    let v = self.expression()?;
                    if self.pos != close {
                        return Err(EvalError::Unknown);
                    }
                    v
                };
                self.pos = close + 1;
                self.cast(v, ty)
            }
            t if t.starts_with("__builtin_")
                && self
                    .sema
                    .tokens
                    .get(self.pos + 1)
                    .is_some_and(|n| n.is("("))
                && !matches!(t, "__builtin_offsetof") =>
            {
                let name = t.to_string();
                self.builtin_call(&name)
            }
            // A built-in trait is called; `__is_x<T>` is a variable
            // template.
            t if (t.starts_with("__is_") || t.starts_with("__has_"))
                && self
                    .sema
                    .tokens
                    .get(self.pos + 1)
                    .is_some_and(|n| n.is("(")) =>
            {
                self.trait_()
            }
            _ if token.kind == TokenKind::Identifier || token.is("::") => self.named(),
            _ => Err(EvalError::Unknown),
        }
    }

    /// A built-in type trait: `__is_same(A, B)` and the like.
    fn trait_(&mut self) -> Result<Value> {
        let name = self.text(0).to_string();
        self.pos += 1;
        if !self.at("(") {
            return Err(EvalError::Unknown);
        }
        let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
        let args = self.split(self.pos + 1, close);
        self.pos = close + 1;
        let ctx = self.ctx.clone();
        let mut types = vec![];
        for a in args {
            // `Args...`: a type for each element of the pack.
            if a.len() > 1 && self.sema.tokens[a.end - 1].is("...") {
                let pattern = a.start..a.end - 1;
                let t = Parser::type_in(&self.sema.tokens, pattern.clone())
                    .ok_or(EvalError::Unknown)?;
                for env in self.sema.expansion_envs(pattern, &ctx)? {
                    let ty = self
                        .sema
                        .resolve_type(&t, &Context::new(ctx.scope, Some(env)));
                    types.push(ty);
                }
                continue;
            }
            let t = Parser::type_in(&self.sema.tokens, a).ok_or(EvalError::Unknown)?;
            types.push(self.sema.resolve_type(&t, &ctx));
        }
        for t in &types {
            if self.sema.is_dependent(*t) {
                return Err(EvalError::Dependent);
            }
        }
        let truth = self.sema.type_trait(&name, &types)?;
        Ok(self.boolean(truth))
    }

    /// `__builtin_offsetof(T, a.b[2])`: a member's offset in bytes.
    fn offsetof(&mut self) -> Result<Value> {
        self.pos += 1;
        if !self.at("(") {
            return Err(EvalError::Unknown);
        }
        let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
        let pieces = self.split(self.pos + 1, close);
        let [ty, designator] = pieces.as_slice() else {
            return Err(EvalError::Unknown);
        };
        let designator = designator.clone();
        self.pos = close + 1;
        let t = Parser::type_in(&self.sema.tokens, ty.clone()).ok_or(EvalError::Unknown)?;
        let mut ty = self.sema.resolve_type(&t, &self.ctx.clone());
        if self.sema.is_dependent(ty) {
            return Err(EvalError::Dependent);
        }
        // Signed: GCC takes a negative array index (`items[-1]`).
        let mut bits = 0i128;
        let mut k = designator.start;
        while k < designator.end {
            let text = self.sema.tokens[k].text.clone();
            match &*text {
                "." => k += 1,
                "[" => {
                    let close = self
                        .matching_from(k, designator.end)
                        .ok_or(EvalError::Unknown)?;
                    let index = self.sema.evaluate(k + 1..close, &self.ctx.clone())?;
                    let c = self.sema.canonical(ty);
                    let c = self.sema.unqualified(c);
                    let Type::ConstantArray { element, .. } = *self.sema.ty(c) else {
                        return Err(EvalError::Unknown);
                    };
                    let (size, _) = self.sema.size_align(element).ok_or(EvalError::Unknown)?;
                    bits = index
                        .integer()
                        .ok_or(EvalError::Unknown)?
                        .checked_mul(i128::from(size) * 8)
                        .and_then(|b| bits.checked_add(b))
                        .ok_or(EvalError::Unknown)?;
                    ty = element;
                    k = close + 1;
                }
                _ => {
                    let record = self.sema.record_of(ty).ok_or(EvalError::Unknown)?;
                    let (offset, field_ty) = self
                        .sema
                        .field_offset(record, &text)
                        .ok_or(EvalError::Unknown)?;
                    bits = bits
                        .checked_add(i128::from(offset))
                        .ok_or(EvalError::Unknown)?;
                    ty = field_ty;
                    k += 1;
                }
            }
        }
        let t = self.sema.intern(Type::Builtin(Builtin::UnsignedLong));
        // Bytes first, then wrapped to `size_t`'s 64 bits.
        let bytes = bits.div_euclid(8).rem_euclid(1 << 64);
        Ok(Value::Integer(bytes, t))
    }

    /// The index of the bracket closing the one at `open`, before `end`.
    pub(crate) fn matching_from(&self, open: usize, end: usize) -> Option<usize> {
        let mut depth = 0;
        for (i, token) in self.sema.tokens.iter().enumerate().take(end).skip(open) {
            match &*token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Splits `start..end` at the commas outside brackets.
    pub(crate) fn split(&self, start: usize, end: usize) -> Vec<Tokens> {
        let mut out = vec![];
        let mut depth = 0i32;
        let mut angle = 0i32;
        let mut from = start;
        for (i, token) in self.sema.tokens.iter().enumerate().take(end).skip(start) {
            match &*token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                // Template arguments follow a name, not a value: `b < a`
                // with `b` a parameter or local, or a number or `)` before
                // it, compares.
                "<" if self.compares(i, start) => {}
                "<" => angle += 1,
                ">" if angle > 0 => angle -= 1,
                ">>" if angle > 0 => angle = (angle - 2).max(0),
                "," if depth == 0 && angle == 0 => {
                    out.push(from..i);
                    from = i + 1;
                }
                _ => {}
            }
        }
        if from < end {
            out.push(from..end);
        }
        out
    }

    /// Whether the `<` at `i` is a comparison: what is before it is not a
    /// name, or names a parameter or local of the function being run.
    fn compares(&self, i: usize, start: usize) -> bool {
        if i == start {
            return true;
        }
        let before = &self.sema.tokens[i - 1];
        if before.kind != TokenKind::Identifier {
            return !matches!(&*before.text, ">" | "operator");
        }
        let qualified = i >= start + 2 && self.sema.tokens[i - 2].is("::");
        !qualified && self.locals.iter().any(|(n, _)| *n == before.text)
    }

    /// Where template arguments that begin at `start` (after the `<`)
    /// end, and the token after their closing `>`. A `>>` whose first half
    /// closes a list inside them stays with them; one whose first half
    /// closes them ends the range.
    pub(crate) fn closing_angle(&self, start: usize) -> Option<(usize, usize)> {
        let mut depth = 0i32;
        let mut angle = 1i32;
        for (i, token) in self
            .sema
            .tokens
            .iter()
            .enumerate()
            .take(self.end)
            .skip(start)
        {
            match &*token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "<" if depth == 0 => angle += 1,
                ">" if depth == 0 => {
                    angle -= 1;
                    if angle == 0 {
                        return Some((i, i + 1));
                    }
                }
                ">>" if depth == 0 => {
                    angle -= 2;
                    if angle == 0 {
                        return Some((i + 1, i + 1));
                    }
                    if angle < 0 {
                        return Some((i, i + 1));
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// A name: an enumerator, a constant, a template's value parameter, a
    /// variable template's specialization, or a type converted to.
    /// Reads a name, with template arguments where its parts take them.
    pub(crate) fn read_name(&mut self) -> Result<Name> {
        let mut name = Name {
            global: self.eat("::"),
            parts: vec![],
        };
        loop {
            // `T::template f<U>`: what follows is a template's name.
            let template_keyword = !name.parts.is_empty() && self.eat("template");
            if self.pos >= self.end || self.sema.tokens[self.pos].kind != TokenKind::Identifier {
                return Err(EvalError::Unknown);
            }
            let at = self.pos;
            let ident: Rc<str> = self.sema.tokens[self.pos].text.clone();
            self.pos += 1;
            let unqualified = if &*ident == "operator" {
                self.operator_name()?
            } else {
                UnqualifiedName::Identifier(ident.clone())
            };
            let mut part = NamePart {
                name: unqualified,
                arguments: None,
                template_keyword,
                at,
            };
            if self.at("<") && (template_keyword || self.part_is_template(&name, &part)) {
                part.arguments = Some(self.template_arguments()?);
            }
            name.parts.push(part);
            if self.at("::") && self.pos + 1 < self.end {
                self.pos += 1;
                continue;
            }
            break;
        }
        Ok(name)
    }

    /// The template arguments written from the `<` at the position through
    /// its `>`, each a type where it names one.
    pub(crate) fn template_arguments(&mut self) -> Result<Vec<TemplateArgument>> {
        let (close, next) = self.closing_angle(self.pos + 1).ok_or(EvalError::Unknown)?;
        let pieces = self.split(self.pos + 1, close);
        let mut args = vec![];
        for p in pieces {
            match Parser::type_in(&self.sema.tokens, p.clone()) {
                Some(t) if self.names_a_type(&t) => args.push(TemplateArgument::Type(t)),
                _ => args.push(TemplateArgument::Expression(p)),
            }
        }
        self.pos = next;
        Ok(args)
    }

    /// The operator an `operator` names, read after it: `new[]`, `()`,
    /// `+=`. A conversion function's name is not read here.
    fn operator_name(&mut self) -> Result<UnqualifiedName> {
        let array = self.text(1) == "[" && self.text(2) == "]";
        let (op, tokens) = match (self.text(0), self.text(1)) {
            ("new", _) if array => (Operator::NewArray, 3),
            ("delete", _) if array => (Operator::DeleteArray, 3),
            ("(", ")") => (Operator::Call, 2),
            ("[", "]") => (Operator::Subscript, 2),
            ("new" | "delete" | "co_await", _) => (
                Operator::from_token(self.text(0)).ok_or(EvalError::Unknown)?,
                1,
            ),
            (t, _)
                if self.pos < self.end
                    && self.sema.tokens[self.pos].kind == TokenKind::Punctuator =>
            {
                (Operator::from_token(t).ok_or(EvalError::Unknown)?, 1)
            }
            _ => return Err(EvalError::Unknown),
        };
        self.pos += tokens;
        Ok(UnqualifiedName::Operator(op))
    }

    /// Whether the name at `i` is a constant function's parameter or
    /// local, which hides any function of that name.
    fn names_local(&self, i: usize) -> bool {
        let t = &self.sema.tokens;
        t[i].kind == TokenKind::Identifier
            && !t.get(i + 1).is_some_and(|n| n.is("::"))
            && self.locals.iter().any(|(n, _)| **n == *t[i].text)
    }

    fn named(&mut self) -> Result<Value> {
        let start = self.pos;
        // A constant function's parameter or local.
        if !self.text(1).starts_with("::") && self.text(0) != "::" {
            let text = self.text(0).to_string();
            if let Some((_, v)) = self.locals.iter().rev().find(|(n, _)| **n == *text) {
                let v = *v;
                self.pos += 1;
                return Ok(v);
            }
        }
        let name = self.read_name()?;
        if self.dry {
            if self.at("(") || self.at("{") {
                self.pos = self.matching(self.pos).ok_or(EvalError::Unknown)? + 1;
            }
            let int = self.int();
            return Ok(Value::Integer(0, int));
        }
        let ctx = self.ctx.clone();
        let mut found = self.sema.resolve_name(&name, &ctx);
        // An enumeration or class named by its declaration is a type:
        // `E(1)` is a functional cast. A function declared by the same
        // name in the scope where the name is found hides it, so the name
        // calls that function; inside the class, its injected name is
        // found first and stays the class.
        if let Some((Found::Entity(e), q)) = found.clone()
            && matches!(
                self.sema.entity(e).kind,
                EntityKind::Enumeration(_) | EntityKind::Record(_)
            )
        {
            let candidates = match name.identifier() {
                Some(id) if !name.is_qualified() => {
                    let mut out = vec![];
                    for c in self.sema.lookup(id, ctx.scope) {
                        out.extend(self.sema.follow(c));
                    }
                    out
                }
                _ => self.sema.overloads(e),
            };
            let function = candidates
                .into_iter()
                .find(|&g| matches!(self.sema.entity(g).kind, EntityKind::Function(_)));
            found = match function {
                Some(f) => Some((Found::Entity(f), q)),
                None => Some((
                    Found::Type(self.sema.type_of_found(Found::Entity(e), q.clone())),
                    q,
                )),
            };
        }
        match found {
            Some((Found::Entity(e), _)) => {
                if let Some(args) = &name.last().arguments
                    && matches!(&self.sema.entity(e).kind, EntityKind::Variable(v) if v.parameters.is_some())
                {
                    let args = self.sema.resolve_arguments(args, &ctx);
                    return self.sema.variable_template_value(e, &args, &ctx);
                }
                if let Some(args) = &name.last().arguments
                    && matches!(self.sema.entity(e).kind, EntityKind::Concept)
                {
                    let args = self.sema.resolve_arguments(args, &ctx);
                    return self.sema.concept_value(e, &args);
                }
                if self.at("(") {
                    return self.call(&name, e);
                }
                self.sema.value_of(e, &ctx)
            }
            Some((Found::Type(t), _)) => {
                // A constant of class type: `R(a, b)`, `R{a, b}`.
                if (self.at("(") || self.at("{")) && self.sema.record_of(t).is_some() {
                    let values = self.list()?;
                    return self.sema.construct(t, &values);
                }
                // A functional cast: `T(x)`, `T{x}`, `T()`.
                if self.at("(") || self.at("{") {
                    let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
                    let empty = close == self.pos + 1;
                    self.pos += 1;
                    let v = if empty {
                        let int = self.int();
                        Value::Integer(0, int)
                    } else {
                        self.expression()?
                    };
                    self.pos = close + 1;
                    return self.cast(v, t);
                }
                if self.sema.is_dependent(t) {
                    return Err(EvalError::Dependent);
                }
                let _ = start;
                Err(EvalError::Unknown)
            }
            None => Err(EvalError::Unknown),
        }
    }

    /// Whether a name part followed by `<` takes template arguments.
    pub(crate) fn part_is_template(&mut self, prefix: &Name, part: &NamePart) -> bool {
        let UnqualifiedName::Identifier(ident) = &part.name else {
            return false;
        };
        if prefix.parts.is_empty() && !prefix.global {
            let found = self.sema.lookup(ident, self.ctx.scope);
            return self.any_template(found);
        }
        let ctx = self.ctx.clone();
        match self.sema.resolve_name(prefix, &ctx) {
            Some((Found::Entity(s), _)) => {
                let found = self.sema.lookup_in(s, ident);
                self.any_template(found)
            }
            Some((Found::Type(t), _)) => match self.sema.record_of(t) {
                Some(r) => {
                    let def = self.sema.definition(r).unwrap_or(r);
                    let found = self.sema.lookup_in(def, ident);
                    self.any_template(found)
                }
                None => true,
            },
            None => false,
        }
    }

    /// Whether any of `found`, using-declarations followed, is a template.
    fn any_template(&mut self, found: Vec<super::EntityId>) -> bool {
        let followed: Vec<super::EntityId> = found
            .into_iter()
            .flat_map(|f| self.sema.follow(f))
            .collect();
        // A class template's specialization, named inside itself, is its
        // template's name too: `span<T>` inside `span<U, N>`.
        followed.iter().any(|f| {
            self.sema.is_template_entity(*f)
                || self.sema.record(*f).is_some_and(|r| r.template.is_some())
        })
    }

    /// A call of a constant function: `f()`, `T::max()`, `bit_ceil(n)`.
    fn call(&mut self, name: &Name, f: super::EntityId) -> Result<Value> {
        let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
        let values = self.items(self.pos + 1, close)?;
        self.pos = close + 1;
        let ctx = self.ctx.clone();
        let explicit = name
            .last()
            .arguments
            .as_ref()
            .map(|a| self.sema.resolve_arguments(a, &ctx));
        let candidates = self.sema.overloads(f);
        // A member function called by its name alone runs on this object.
        let method = matches!(&self.sema.entity(f).kind,
            EntityKind::Function(func) if func.kind == super::FunctionKind::Method && !func.is_static);
        let this = if method { self.this } else { None };
        self.sema
            .call_function(&candidates, explicit.as_deref(), &values, this)
    }

    /// A lambda called where it is written, with no captures or capturing
    /// by default: its body run with the arguments and the locals here.
    fn lambda_call(&mut self) -> Result<Value> {
        let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
        if !(close == self.pos + 1 || (close == self.pos + 2 && matches!(self.text(1), "=" | "&")))
        {
            return Err(EvalError::Unknown);
        }
        self.pos = close + 1;
        let mut names: Vec<Rc<str>> = vec![];
        if self.at("(") {
            let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
            for r in self.split(self.pos + 1, close) {
                let last = self.sema.tokens[r.end - 1].clone();
                if last.kind != TokenKind::Identifier || r.len() < 2 {
                    return Err(EvalError::Unknown);
                }
                names.push(last.text.clone());
            }
            self.pos = close + 1;
        }
        while matches!(
            self.text(0),
            "constexpr" | "consteval" | "mutable" | "noexcept"
        ) {
            self.pos += 1;
        }
        if self.at("->") {
            while !self.at("{") && self.pos < self.end {
                self.pos += 1;
            }
        }
        if !self.at("{") {
            return Err(EvalError::Unknown);
        }
        let open = self.pos;
        let body_close = self.matching(open).ok_or(EvalError::Unknown)?;
        self.pos = body_close + 1;
        if !self.at("(") || self.dry {
            return Err(EvalError::Unknown);
        }
        let values = self.list()?;
        if values.len() != names.len() {
            return Err(EvalError::Unknown);
        }
        let mut locals = (*self.locals).clone();
        locals.extend(names.into_iter().zip(values));
        let ctx = self.ctx.clone();
        self.sema.run_lambda(ctx, locals, open, body_close)
    }

    /// The values of a parenthesized or braced list's elements, from its
    /// opening bracket at `self.pos`, which is left after its closing one.
    fn list(&mut self) -> Result<Vec<Value>> {
        let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
        let values = self.items(self.pos + 1, close)?;
        self.pos = close + 1;
        Ok(values)
    }

    /// The values of the comma-separated items in `start..end`, an item
    /// `pattern...` expanded once for each element of the function
    /// parameter packs it names (`rest...`, `f(rest)...`).
    pub(crate) fn items(&mut self, start: usize, end: usize) -> Result<Vec<Value>> {
        let mut values = vec![];
        if end <= start {
            return Ok(values);
        }
        for r in self.split(start, end) {
            if r.len() < 2 || !self.sema.tokens[r.end - 1].is("...") {
                values.push(self.sub(r)?);
                continue;
            }
            let pattern = r.start..r.end - 1;
            // The packs it names, by their element counts.
            let mut packs: Vec<(Rc<str>, usize)> = vec![];
            for i in pattern.clone() {
                let t = &self.sema.tokens[i];
                if t.kind != TokenKind::Identifier || packs.iter().any(|(n, _)| *n == t.text) {
                    continue;
                }
                let marker = super::pack_local(&t.text);
                if let Some((_, v)) = self.locals.iter().rev().find(|(n, _)| *n == marker) {
                    let n = v.integer().ok_or(EvalError::Unknown)? as usize;
                    packs.push((t.text.clone(), n));
                }
            }
            let Some(&(_, n)) = packs.first() else {
                // Template parameter packs: `Max(AlignOf<Elements>::value...)`,
                // the pattern read with each element's arguments.
                let ctx = self.ctx.clone();
                for env in self.sema.expansion_envs(pattern.clone(), &ctx)? {
                    let outer =
                        std::mem::replace(&mut self.ctx, Context::new(ctx.scope, Some(env)));
                    let v = self.sub(pattern.clone());
                    self.ctx = outer;
                    values.push(v?);
                }
                continue;
            };
            let outer = self.locals.clone();
            for k in 0..n {
                let mut locals = (*outer).clone();
                for (name, _) in &packs {
                    let element = super::pack_element(name, k);
                    let v = outer
                        .iter()
                        .rev()
                        .find(|(e, _)| *e == element)
                        .map(|(_, v)| *v)
                        .ok_or(EvalError::Unknown)?;
                    locals.push((name.clone(), v));
                }
                self.locals = Rc::new(locals);
                let v = self.sub(pattern.clone());
                self.locals = outer.clone();
                values.push(v?);
            }
        }
        Ok(values)
    }

    /// The value of the expression in `r`, read as this one is.
    pub(crate) fn sub(&mut self, r: Tokens) -> Result<Value> {
        let (pos, end) = (self.pos, self.end);
        self.pos = r.start;
        self.end = r.end;
        let v = self.expression();
        let whole = self.pos == self.end;
        self.pos = pos;
        self.end = end;
        let v = v?;
        if !whole {
            return Err(EvalError::Unknown);
        }
        Ok(v)
    }

    /// A compiler built-in on integers: `__builtin_clzg(x, 64)`,
    /// `__builtin_popcount(x)`, `__builtin_expect(x, 1)`.
    fn builtin_call(&mut self, name: &str) -> Result<Value> {
        // `__builtin_LINE()` and `__builtin_COLUMN()`: where they are
        // written. In a default argument they name the call using it,
        // which this evaluation does not know, so it gives no value; nor
        // do the builtins naming text, which constants do not hold here.
        if matches!(name, "__builtin_LINE" | "__builtin_COLUMN") && self.text(2) == ")" {
            let at = self.pos;
            self.pos += 3;
            if self.sema.reading_default {
                return Err(EvalError::Unknown);
            }
            let (_, line, column) = self.sema.source_position(at).ok_or(EvalError::Unknown)?;
            let n = if name == "__builtin_LINE" {
                line
            } else {
                column
            };
            let t = self.sema.intern(Type::Builtin(super::Builtin::UnsignedInt));
            return Ok(Value::Integer(n as i128, t));
        }
        if matches!(
            name,
            "__builtin_FILE" | "__builtin_FILE_NAME" | "__builtin_FUNCTION"
        ) {
            return Err(EvalError::Unknown);
        }
        self.pos += 1;
        let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
        if self.dry {
            self.pos = close + 1;
            let int = self.int();
            return Ok(Value::Integer(0, int));
        }
        let mut values = vec![];
        if close > self.pos + 1 {
            for r in self.split(self.pos + 1, close) {
                values.push(self.sub(r)?);
            }
        }
        self.pos = close + 1;
        let int = self.int();
        let first = values.first().copied().ok_or(EvalError::Unknown)?;
        let Value::Integer(x, t) = first else {
            return Err(EvalError::Unknown);
        };
        // The width of the operand's type: the generic forms take any
        // unsigned integer, the others say theirs by suffix.
        let base = name.trim_start_matches("__builtin_");
        let (op, width) = if let Some(op) = base.strip_suffix('g') {
            let bits = self
                .sema
                .size_align(t)
                .map(|(s, _)| s * 8)
                .ok_or(EvalError::Unknown)?;
            (op, bits as u32)
        } else if let Some(op) = base.strip_suffix("ll") {
            (op, 64)
        } else if let Some(op) = base.strip_suffix('l') {
            (op, 64)
        } else {
            (base, 32)
        };
        let mask: u128 = if width >= 128 {
            u128::MAX
        } else {
            (1u128 << width) - 1
        };
        let u = (x as u128) & mask;
        let result: i128 = match op {
            "expect" | "expect_with_probability" | "assume_aligned" => return Ok(first),
            "constant_p" => 1,
            "popcount" | "parity" => {
                let n = u.count_ones() as i128;
                if op == "parity" { n & 1 } else { n }
            }
            "clz" | "ctz" => {
                if u == 0 {
                    // `__builtin_clzg(0, fallback)` gives the fallback; the
                    // others have no value at 0.
                    return match values.get(1) {
                        Some(Value::Integer(v, _)) => Ok(Value::Integer(*v, int)),
                        _ => Err(EvalError::Unknown),
                    };
                }
                if op == "clz" {
                    (u.leading_zeros() - (128 - width)) as i128
                } else {
                    u.trailing_zeros() as i128
                }
            }
            "ffs" => {
                if u == 0 {
                    0
                } else {
                    u.trailing_zeros() as i128 + 1
                }
            }
            "bswap16" | "bswap32" | "bswap64" => {
                let bytes = (op[5..].parse::<u32>().unwrap_or(32)) / 8;
                let mut out: u128 = 0;
                for k in 0..bytes {
                    out |= ((u >> (8 * k)) & 0xff) << (8 * (bytes - 1 - k));
                }
                return Ok(Value::Integer(out as i128, t));
            }
            _ => return Err(EvalError::Unknown),
        };
        Ok(Value::Integer(result, int))
    }
}

/// An integer literal's value and type.
pub(crate) fn number(text: &str) -> Option<(i128, Builtin)> {
    let text: String = text.chars().filter(|c| *c != '\'').collect();
    let lower = text.to_ascii_lowercase();
    let digits_end = lower
        .char_indices()
        .rev()
        .take_while(|(_, c)| matches!(c, 'u' | 'l' | 'z'))
        .last()
        .map(|(i, _)| i)
        .unwrap_or(lower.len());
    let (digits, suffix) = lower.split_at(digits_end);
    // A hex literal's `u` or `l` are digits only when they are hex digits.
    let (digits, suffix) = if digits.starts_with("0x") {
        (digits, suffix)
    } else if digits.contains('.') || digits.contains('e') && !digits.starts_with("0x") {
        return None;
    } else {
        (digits, suffix)
    };
    let (radix, body) = if let Some(h) = digits.strip_prefix("0x") {
        (16, h)
    } else if let Some(b) = digits.strip_prefix("0b") {
        (2, b)
    } else if digits.len() > 1 && digits.starts_with('0') {
        (8, &digits[1..])
    } else {
        (10, digits)
    };
    let v = u128::from_str_radix(body, radix).ok()? as i128;
    let unsigned = suffix.contains('u');
    let longs = suffix.matches('l').count();
    let decimal = radix == 10;
    let b = match (unsigned, longs) {
        (false, 0) if v <= i32::MAX as i128 => Builtin::Int,
        (false, 0) if !decimal && v <= u32::MAX as i128 => Builtin::UnsignedInt,
        (true, 0) if v <= u32::MAX as i128 => Builtin::UnsignedInt,
        (false, 0 | 1) if v <= i64::MAX as i128 => Builtin::Long,
        (true, _) => Builtin::UnsignedLong,
        (false, _) if v <= i64::MAX as i128 => Builtin::LongLong,
        _ => Builtin::UnsignedLong,
    };
    Some((v, b))
}

/// A character literal's value.
pub(crate) fn character(text: &str) -> Option<i128> {
    let start = text.find('\'')?;
    let inner = &text[start + 1..text.len() - 1];
    let mut chars = inner.chars();
    let c = chars.next()?;
    if c != '\\' {
        return Some(c as i128);
    }
    let rest: String = chars.collect();
    Some(match rest.as_str() {
        "n" => 10,
        "t" => 9,
        "r" => 13,
        "0" => 0,
        "\\" => 92,
        "'" => 39,
        "\"" => 34,
        "a" => 7,
        "b" => 8,
        "f" => 12,
        "v" => 11,
        r if r.starts_with('x') => i128::from_str_radix(&r[1..], 16).ok()?,
        r => i128::from_str_radix(r, 8).ok()?,
    })
}
