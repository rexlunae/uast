//! Constant functions run: `std::bit_ceil(n)`, `base::bits::BitWidth(x)`,
//! their parameters bound to the arguments' values and their statements
//! followed.

use std::rc::Rc;

use super::{
    Arg, Category, Context, EntityId, EntityKind, Env, EvalError, Evaluator, Flow, Sema, Type,
    TypeId, Value,
};
use crate::Parser;
use crate::syntax::{AssignOperator, BinaryOperator, Definition, Tokens, TypeName};

type Result<T> = std::result::Result<T, EvalError>;

/// Clang's limits on constant evaluation (`-fconstexpr-depth` and
/// `-fconstexpr-steps`): a program that compiles stays within them, and
/// one that does not is not a constant.
pub(crate) const DEPTH: usize = 512;
const STEPS: usize = 1_048_576;

/// Runs one call of a constant function.
pub(crate) struct Interpreter<'s> {
    sema: &'s mut Sema,
    ctx: Context,
    /// Parameters and locals by name, the latest last.
    locals: Vec<(Rc<str>, Value)>,
    steps: usize,
    /// The object a member function runs on.
    this: Option<Value>,
}

impl Sema {
    /// The functions a call naming `f` chooses among: those `f`'s scope
    /// declares by its name.
    pub(crate) fn overloads(&mut self, f: EntityId) -> Vec<EntityId> {
        let name = self.entity(f).name.clone();
        let mut out = vec![];
        if let Some(parent) = self.entity(f).parent {
            let scope = self.definition(parent).unwrap_or(parent);
            for c in self.lookup_in(scope, &name) {
                for g in self.follow(c) {
                    if matches!(self.entity(g).kind, EntityKind::Function(_)) && !out.contains(&g) {
                        out.push(g);
                    }
                }
            }
        }
        if !out.contains(&f) {
            out.push(f);
        }
        out
    }

    /// The value a call of a constant function gives: the overload chosen
    /// for the arguments' types, run with their values.
    pub(crate) fn call_function(
        &mut self,
        candidates: &[EntityId],
        explicit: Option<&[Arg]>,
        values: &[Value],
        this: Option<Value>,
    ) -> Result<Value> {
        let mut args = vec![];
        for v in values {
            args.push((self.value_type(*v)?, Category::PRValue));
        }
        let (f, result, env) = self.choose_with_env(candidates, explicit, &args)?;
        if self.calls >= DEPTH {
            return Err(EvalError::Unknown);
        }
        if !self.is_constexpr_function(f) {
            self.nonconstant_calls += 1;
        }
        self.calls += 1;
        let v = self.run_function(f, result, env, values, this);
        self.calls -= 1;
        v
    }

    /// Whether a call of `f` may be part of a constant expression: it, or
    /// its definition, is `constexpr` or `consteval`, or it is a lambda's
    /// call operator, which is when it can be.
    fn is_constexpr_function(&mut self, f: EntityId) -> bool {
        let declared = |s: &Sema, g: EntityId| matches!(&s.entity(g).kind, EntityKind::Function(h) if h.constexpr);
        if declared(self, f) || self.with_body(f).is_some_and(|g| declared(self, g)) {
            return true;
        }
        let parent = self.entity(f).parent;
        self.closures.values().any(|r| Some(*r) == parent)
    }

    /// The declaration of `f` with its body: `f`, or the redeclaration of
    /// it whose parameters have the same types.
    pub(crate) fn with_body(&mut self, f: EntityId) -> Option<EntityId> {
        let has_body = |s: &Sema, g: EntityId| match &s.entity(g).kind {
            EntityKind::Function(func) => matches!(func.definition, Definition::Body(_)),
            _ => false,
        };
        if has_body(self, f) {
            return Some(f);
        }
        let key = self.signature(f)?;
        self.overloads(f)
            .into_iter()
            .find(|&g| g != f && has_body(self, g) && self.signature(g).as_ref() == Some(&key))
    }

    /// What tells a function apart from its overloads: whether it is a
    /// template, its parameters' types with top-level qualifiers dropped
    /// (template parameters spelled by their place), whether it is
    /// variadic, and a member function's qualifiers.
    pub(crate) fn signature(&mut self, f: EntityId) -> Option<(bool, Vec<String>, bool, String)> {
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return None;
        };
        let TypeName::Function(ft) = &*func.ty else {
            return None;
        };
        let ctx = self.context_of(f);
        let mut types = vec![];
        let was = std::mem::replace(&mut self.parameters_by_place, true);
        let was_linkage = std::mem::replace(&mut self.linkage_spellings, true);
        for p in &ft.parameters {
            let t = self.resolve_type(&p.ty, &ctx);
            let t = self.canonical(t);
            let t = self.unqualified(t);
            // A parameter declared an array or a function is a pointer.
            let t = match self.ty(t).clone() {
                Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                    self.intern(Type::Pointer(element))
                }
                Type::Function { .. } => self.intern(Type::Pointer(t)),
                _ => t,
            };
            types.push(self.spelling(t));
        }
        self.parameters_by_place = was;
        self.linkage_spellings = was_linkage;
        let qualifiers = format!("{:?} {:?}", ft.qualifiers, ft.reference);
        Some((func.parameters.is_some(), types, ft.variadic, qualifiers))
    }

    fn run_function(
        &mut self,
        f: EntityId,
        result: TypeId,
        env: Option<Rc<Env>>,
        values: &[Value],
        this: Option<Value>,
    ) -> Result<Value> {
        let def = self.with_body(f).ok_or(EvalError::Unknown)?;
        let EntityKind::Function(func) = self.entity(def).kind.clone() else {
            return Err(EvalError::Unknown);
        };
        let Definition::Body(body) = func.definition.clone() else {
            return Err(EvalError::Unknown);
        };
        let TypeName::Function(ft) = &*func.ty else {
            return Err(EvalError::Unknown);
        };
        if body.is_empty() || !self.tokens[body.start].is("{") {
            return Err(EvalError::Unknown);
        }
        // The definition's own template parameters stand for the chosen
        // declaration's when they are the same entity; otherwise its
        // environment is the declaration's.
        let ctx = Context::new(def, env);
        let mut locals = self.member_locals(this);
        locals.extend(self.bind_parameters(ft, values, &ctx)?);
        let mut it = Interpreter {
            sema: self,
            ctx,
            locals,
            steps: 0,
            this,
        };
        match it.block(body.start, body.end - 1)? {
            Flow::Return(v) => Ok(self.converted(v, result)),
            _ => Err(EvalError::Unknown),
        }
    }

    /// An object's members by name, as locals of a member function run on
    /// it.
    pub(crate) fn member_locals(&self, this: Option<Value>) -> Vec<(Rc<str>, Value)> {
        let Some(Value::Object(o)) = this else {
            return vec![];
        };
        self.object(o)
            .fields
            .iter()
            .map(|(f, v)| (self.entity(*f).name.clone(), *v))
            .collect()
    }

    /// A function's parameters by name, bound to arguments' values or
    /// their defaults.
    pub(crate) fn bind_parameters(
        &mut self,
        ft: &crate::syntax::FunctionType,
        values: &[Value],
        ctx: &Context,
    ) -> Result<Vec<(Rc<str>, Value)>> {
        let mut locals = vec![];
        for (i, p) in ft.parameters.iter().enumerate() {
            // A function parameter pack, last: the rest of the values, as
            // its elements and their count, which `rest...` expands.
            if let TypeName::Pack(inner) = &p.ty {
                if i + 1 != ft.parameters.len() {
                    return Err(EvalError::Unknown);
                }
                let rest = values.get(i..).unwrap_or(&[]);
                // Each element converted to its own parameter's type.
                let types = self.pack_element_types(inner, ctx);
                if types.len() != rest.len() {
                    return Err(EvalError::Unknown);
                }
                if let Some(n) = &p.name {
                    for (k, (v, t)) in rest.iter().zip(types).enumerate() {
                        let v = self.convert_to(*v, t)?;
                        locals.push((super::pack_element(n, k), v));
                    }
                    let size_t = self.intern(Type::Builtin(super::Builtin::UnsignedLong));
                    locals.push((
                        super::pack_local(n),
                        Value::Integer(rest.len() as i128, size_t),
                    ));
                }
                return Ok(locals);
            }
            let pt = self.resolve_type(&p.ty, ctx);
            let v = match values.get(i) {
                Some(v) => *v,
                None => match &p.default {
                    Some(d) => {
                        let outer = std::mem::replace(&mut self.reading_default, true);
                        let v = self.evaluate(d.clone(), ctx);
                        self.reading_default = outer;
                        v?
                    }
                    None => return Err(EvalError::Unknown),
                },
            };
            let v = self.convert_to(v, pt)?;
            if let Some(n) = &p.name {
                locals.push((n.clone(), v));
            }
        }
        if values.len() > ft.parameters.len() {
            return Err(EvalError::Unknown);
        }
        Ok(locals)
    }

    /// A lambda's body run with `locals`: the value it returns.
    pub(crate) fn run_lambda(
        &mut self,
        ctx: Context,
        locals: Vec<(Rc<str>, Value)>,
        open: usize,
        close: usize,
    ) -> Result<Value> {
        if self.calls >= DEPTH {
            return Err(EvalError::Unknown);
        }
        self.calls += 1;
        let mut it = Interpreter {
            sema: self,
            ctx,
            locals,
            steps: 0,
            this: None,
        };
        let flow = it.block(open, close);
        self.calls -= 1;
        match flow? {
            Flow::Return(v) => Ok(v),
            _ => Err(EvalError::Unknown),
        }
    }

    /// Runs the statements of a block from `open`, its `{`, to `close`,
    /// with `locals`; the locals as the block leaves them.
    pub(crate) fn run_block_with(
        &mut self,
        ctx: Context,
        locals: Vec<(Rc<str>, Value)>,
        open: usize,
        close: usize,
    ) -> Result<Vec<(Rc<str>, Value)>> {
        let mut it = Interpreter {
            sema: self,
            ctx,
            locals,
            steps: 0,
            this: None,
        };
        match it.block(open, close)? {
            Flow::Normal | Flow::Return(_) => Ok(it.locals),
            _ => Err(EvalError::Unknown),
        }
    }

    /// A value converted to a type, as initializing a parameter, local or
    /// result of that type does.
    pub(crate) fn converted(&mut self, v: Value, ty: TypeId) -> Value {
        let c = self.canonical(ty);
        let c = match *self.ty(c) {
            Type::LValueReference(i) | Type::RValueReference(i) => self.canonical(i),
            _ => c,
        };
        let u = self.unqualified(c);
        match (v, self.ty(u)) {
            (Value::Integer(i, _), Type::Builtin(_) | Type::Enum(_)) => {
                let i = super::instantiate::convert_value(self, i, u);
                Value::Integer(i, u)
            }
            _ => v,
        }
    }
}

impl Interpreter<'_> {
    fn text(&self, i: usize) -> &str {
        self.sema.tokens.get(i).map_or("", |t| &*t.text)
    }

    /// The index of the bracket closing the one at `open`.
    fn matching(&self, open: usize) -> Result<usize> {
        let mut depth = 0i32;
        for i in open..self.sema.tokens.len() {
            match self.text(i) {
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

    /// The index of the first `t` at bracket depth 0 in `from..end`.
    fn find(&self, t: &str, from: usize, end: usize) -> Result<usize> {
        let mut depth = 0i32;
        for i in from..end {
            match self.text(i) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                x if x == t && depth == 0 => return Ok(i),
                _ => {}
            }
        }
        Err(EvalError::Unknown)
    }

    fn eval(&mut self, r: Tokens) -> Result<Value> {
        let mut e = Evaluator {
            sema: self.sema,
            pos: r.start,
            end: r.end,
            ctx: self.ctx.clone(),
            locals: Rc::new(self.locals.clone()),
            dry: false,
            this: self.this,
        };
        let v = e.expression()?;
        if e.pos != e.end {
            return Err(EvalError::Unknown);
        }
        Ok(v)
    }

    fn truth(&mut self, r: Tokens) -> Result<bool> {
        let v = self.eval(r)?;
        Ok(v.integer().ok_or(EvalError::Unknown)? != 0)
    }

    /// Runs the block whose braces are at `open` and `close`.
    fn block(&mut self, open: usize, close: usize) -> Result<Flow> {
        let mark = self.locals.len();
        // The aliases the block declares end with it.
        let scope = self.ctx.scope;
        let mut pos = open + 1;
        let mut flow = Flow::Normal;
        while pos < close {
            let (f, next) = self.statement(pos, close)?;
            pos = next;
            if !matches!(f, Flow::Normal) {
                flow = f;
                break;
            }
        }
        self.locals.truncate(mark);
        self.ctx.scope = scope;
        Ok(flow)
    }

    /// The statement at `pos` that is a branch's or a loop's body: a
    /// scope of its own, braced or not, so a name it declares (an alias,
    /// a local) ends with it.
    fn substatement(&mut self, pos: usize, end: usize) -> Result<(Flow, usize)> {
        let mark = self.locals.len();
        let scope = self.ctx.scope;
        let r = self.statement(pos, end);
        self.locals.truncate(mark);
        self.ctx.scope = scope;
        r
    }

    /// The index just past the statement at `pos`.
    fn skip(&self, pos: usize, end: usize) -> Result<usize> {
        match self.text(pos) {
            "{" => Ok(self.matching(pos)? + 1),
            "if" => {
                let mut p = pos + 1;
                while matches!(self.text(p), "constexpr" | "!" | "consteval") {
                    p += 1;
                }
                if self.text(p) == "{" {
                    // `if consteval { ... }`
                    let after = self.matching(p)? + 1;
                    return self.skip_else(after, end);
                }
                let after = self.skip(self.matching(p)? + 1, end)?;
                self.skip_else(after, end)
            }
            "for" | "while" | "switch" => self.skip(self.matching(pos + 1)? + 1, end),
            "do" => {
                let after = self.skip(pos + 1, end)?;
                Ok(self.find(";", after, end)? + 1)
            }
            _ => Ok(self.find(";", pos, end)? + 1),
        }
    }

    fn skip_else(&self, after: usize, end: usize) -> Result<usize> {
        if self.text(after) == "else" {
            self.skip(after + 1, end)
        } else {
            Ok(after)
        }
    }

    /// Runs the statement at `pos`; how it ended and the index past it.
    fn statement(&mut self, pos: usize, end: usize) -> Result<(Flow, usize)> {
        self.steps += 1;
        if self.steps > STEPS {
            return Err(EvalError::Unknown);
        }
        match self.text(pos) {
            "{" => {
                let close = self.matching(pos)?;
                Ok((self.block(pos, close)?, close + 1))
            }
            ";" => Ok((Flow::Normal, pos + 1)),
            "return" => {
                let semi = self.find(";", pos, end)?;
                if semi == pos + 1 {
                    return Err(EvalError::Unknown);
                }
                let v = self.eval(pos + 1..semi)?;
                Ok((Flow::Return(v), semi + 1))
            }
            "if" => self.if_(pos, end),
            "while" => {
                let close = self.matching(pos + 1)?;
                let after = self.skip(close + 1, end)?;
                loop {
                    if !self.truth(pos + 2..close)? {
                        break;
                    }
                    match self.substatement(close + 1, after)?.0 {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok((Flow::Return(v), after)),
                        Flow::Normal | Flow::Continue => {}
                    }
                }
                Ok((Flow::Normal, after))
            }
            "do" => {
                let body_end = self.skip(pos + 1, end)?;
                // `while ( cond ) ;`
                let open = body_end + 1;
                let close = self.matching(open)?;
                loop {
                    match self.substatement(pos + 1, body_end)?.0 {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok((Flow::Return(v), close + 2)),
                        Flow::Normal | Flow::Continue => {}
                    }
                    if !self.truth(open + 1..close)? {
                        break;
                    }
                }
                Ok((Flow::Normal, close + 2))
            }
            "for" => self.for_(pos, end),
            "break" => Ok((Flow::Break, self.find(";", pos, end)? + 1)),
            "continue" => Ok((Flow::Continue, self.find(";", pos, end)? + 1)),
            "static_assert" => Ok((Flow::Normal, self.find(";", pos, end)? + 1)),
            // `using A = T;`, `typedef T A;`: `A` names `T` from here
            // on in the block, as the lowering reads it.
            "using" if self.text(pos + 2) == "=" => {
                let semi = self.find(";", pos, end)?;
                let ty =
                    Parser::type_in(&self.sema.tokens, pos + 3..semi).ok_or(EvalError::Unknown)?;
                let name = Rc::from(self.text(pos + 1));
                self.ctx.scope = self.sema.local_alias(pos + 1, name, ty, self.ctx.scope);
                Ok((Flow::Normal, semi + 1))
            }
            "typedef" => {
                let semi = self.find(";", pos, end)?;
                let named = semi - 1;
                if !self.sema.simple_typedef(pos, named) {
                    return Err(EvalError::Unknown);
                }
                let ty =
                    Parser::type_in(&self.sema.tokens, pos + 1..named).ok_or(EvalError::Unknown)?;
                let name = Rc::from(self.text(named));
                self.ctx.scope = self.sema.local_alias(named, name, ty, self.ctx.scope);
                Ok((Flow::Normal, semi + 1))
            }
            "switch" | "goto" | "using" | "try" | "throw" => Err(EvalError::Unknown),
            _ => {
                let semi = self.find(";", pos, end)?;
                self.simple(pos, semi)?;
                Ok((Flow::Normal, semi + 1))
            }
        }
    }

    fn if_(&mut self, pos: usize, end: usize) -> Result<(Flow, usize)> {
        let mut p = pos + 1;
        if self.text(p) == "constexpr" {
            p += 1;
        }
        // `if consteval` holds while a constant is evaluated.
        let (truth, then_start) = if self.text(p) == "consteval"
            || (self.text(p) == "!" && self.text(p + 1) == "consteval")
        {
            let negated = self.text(p) == "!";
            let open = if negated { p + 2 } else { p + 1 };
            (!negated, open)
        } else {
            let close = self.matching(p)?;
            if self.find(";", p + 1, close).is_ok() {
                // `if (init; cond)`
                return Err(EvalError::Unknown);
            }
            (self.truth(p + 1..close)?, close + 1)
        };
        let then_end = self.skip(then_start, end)?;
        let after = self.skip_else(then_end, end)?;
        let flow = if truth {
            self.substatement(then_start, then_end)?.0
        } else if after > then_end {
            self.substatement(then_end + 1, after)?.0
        } else {
            Flow::Normal
        };
        Ok((flow, after))
    }

    fn for_(&mut self, pos: usize, end: usize) -> Result<(Flow, usize)> {
        let open = pos + 1;
        let close = self.matching(open)?;
        let after = self.skip(close + 1, end)?;
        let first = self.find(";", open + 1, close)?;
        let second = self.find(";", first + 1, close)?;
        if self.find(":", open + 1, first).is_ok() {
            // A range-for.
            return Err(EvalError::Unknown);
        }
        // What the init-statement declares, a constant's scope among it,
        // ends with the loop.
        let mark = self.locals.len();
        let scope = self.ctx.scope;
        let r = self.for_loop(open, first, second, close, after);
        self.locals.truncate(mark);
        self.ctx.scope = scope;
        Ok((r?, after))
    }

    /// `for (init; cond; step) body` run, `open`, `first`, `second` and
    /// `close` its parentheses and semicolons, `after` past its body.
    fn for_loop(
        &mut self,
        open: usize,
        first: usize,
        second: usize,
        close: usize,
        after: usize,
    ) -> Result<Flow> {
        if first > open + 1 {
            self.simple(open + 1, first)?;
        }
        let mut flow = Flow::Normal;
        loop {
            self.steps += 1;
            if self.steps > STEPS {
                return Err(EvalError::Unknown);
            }
            if second > first + 1 && !self.truth(first + 1..second)? {
                break;
            }
            match self.substatement(close + 1, after)?.0 {
                Flow::Break => break,
                Flow::Return(v) => {
                    flow = Flow::Return(v);
                    break;
                }
                Flow::Normal | Flow::Continue => {}
            }
            if close > second + 1 {
                self.simple(second + 1, close)?;
            }
        }
        Ok(flow)
    }

    /// The local named by the identifier at `i`, by index.
    fn local_at(&self, i: usize) -> Option<usize> {
        let t = self.text(i);
        self.locals.iter().rposition(|(n, _)| **n == *t)
    }

    /// A declaration, assignment, increment or other expression in
    /// `start..semi`.
    fn simple(&mut self, start: usize, semi: usize) -> Result<()> {
        // `++i`, `--i`, `i++`, `i--`
        if semi == start + 2 {
            let step = |t: &str| match t {
                "++" => Some(1),
                "--" => Some(-1),
                _ => None,
            };
            let stepped = match (step(self.text(start)), step(self.text(start + 1))) {
                (Some(by), _) => Some((by, start + 1)),
                (_, Some(by)) => Some((by, start)),
                _ => None,
            };
            if let Some((by, at)) = stepped
                && let Some(k) = self.local_at(at)
            {
                let (name, v) = self.locals[k].clone();
                let Value::Integer(i, t) = v else {
                    return Err(EvalError::Unknown);
                };
                let i = i + by;
                let v = self.sema.converted(Value::Integer(i, t), t);
                self.locals[k] = (name, v);
                return Ok(());
            }
        }
        // `a[i] = e`, `a[i] += e`, ...
        if let Some(k) = self.local_at(start)
            && self.text(start + 1) == "["
        {
            let close = self.matching(start + 1)?;
            if let Some(op) = AssignOperator::from_token(self.text(close + 1)) {
                let index = self.eval(start + 2..close)?;
                let rhs = self.eval(close + 2..semi)?;
                let (name, array) = self.locals[k].clone();
                let Value::Object(o) = array else {
                    return Err(EvalError::Unknown);
                };
                let mut object = self.sema.object(o).clone();
                let i = index
                    .integer()
                    .and_then(|i| usize::try_from(i).ok())
                    .filter(|i| *i < object.fields.len())
                    .ok_or(EvalError::Unknown)?;
                let old = object.fields[i].1;
                let v = self.assigned(op, old, rhs)?;
                let mut fields = object.fields.to_vec();
                fields[i].1 = v;
                object.fields = Rc::from(fields);
                let v = self.sema.object_value(object);
                self.locals[k] = (name, v);
                return Ok(());
            }
        }
        // `i = e`, `i += e`, ...
        if let Some(k) = self.local_at(start)
            && let Some(op) = AssignOperator::from_token(self.text(start + 1))
        {
            let rhs = self.eval(start + 2..semi)?;
            let (name, old) = self.locals[k].clone();
            let v = self.assigned(op, old, rhs)?;
            self.locals[k] = (name, v);
            return Ok(());
        }
        if self.declaration(start, semi)? {
            return Ok(());
        }
        // Another expression: an assertion, a call for its effects. What
        // the function returns does not depend on it.
        Ok(())
    }

    /// A local's declaration (`const unsigned n = e;`, `auto x{e};`),
    /// if `start..semi` is one.
    fn declaration(&mut self, start: usize, semi: usize) -> Result<bool> {
        let mut p = start;
        loop {
            match self.text(p) {
                "const" | "constexpr" | "static" | "volatile" | "register" | "inline" => p += 1,
                "[" if self.text(p + 1) == "[" => p = self.matching(p)? + 1,
                _ => break,
            }
        }
        // The declarator's name, before `=`, `{` or `(`, or the end.
        let mut depth = 0i32;
        let mut stop = semi;
        for i in p..semi {
            match self.text(i) {
                "=" | "{" if depth == 0 => {
                    stop = i;
                    break;
                }
                "(" if depth == 0 && i > p + 1 => {
                    stop = i;
                    break;
                }
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                _ => {}
            }
        }
        if stop <= p + 1 {
            return Ok(false);
        }
        // An array: `T items[] = {...}`, `T items[N]{}`.
        if self.text(stop - 1) == "]" {
            return self.array_declaration(start, p, stop, semi);
        }
        let name_at = stop - 1;
        if self.sema.tokens[name_at].kind != crate::TokenKind::Identifier {
            return Ok(false);
        }
        let auto = (p..name_at).all(|i| matches!(self.text(i), "auto" | "const" | "&" | "&&"));
        let ty = if auto {
            None
        } else {
            let Some(t) = Parser::type_in(&self.sema.tokens, p..name_at) else {
                return Ok(false);
            };
            let ctx = self.ctx.clone();
            Some(self.sema.resolve_type(&t, &ctx))
        };
        // A constant of class type.
        if let Some(t) = ty
            && self.sema.record_of(t).is_some()
        {
            let values = match self.text(stop) {
                "{" | "(" => {
                    let close = self.matching(stop)?;
                    self.list(stop + 1..close)?
                }
                "=" if self.text(stop + 1) == "{" => {
                    let close = self.matching(stop + 1)?;
                    self.list(stop + 2..close)?
                }
                "=" => vec![self.eval(stop + 1..semi)?],
                _ => vec![],
            };
            let value = self.sema.construct(t, &values)?;
            let name = self.sema.tokens[name_at].text.clone();
            let declared = self.written_type(start, name_at, None)?;
            self.declare_local(name_at, name, declared, value);
            return Ok(true);
        }
        let value = match self.text(stop) {
            "=" => self.eval(stop + 1..semi)?,
            "{" | "(" => {
                let close = self.matching(stop)?;
                if close == stop + 1 {
                    let t = ty.ok_or(EvalError::Unknown)?;
                    Value::Integer(0, t)
                } else {
                    self.eval(stop + 1..close)?
                }
            }
            _ => {
                let t = ty.ok_or(EvalError::Unknown)?;
                Value::Integer(0, t)
            }
        };
        let value = match ty {
            Some(t) => self.sema.convert_to(value, t)?,
            None => value,
        };
        let name = self.sema.tokens[name_at].text.clone();
        let deduced = match ty {
            Some(_) => None,
            None => Some(self.sema.value_type(value)?),
        };
        let declared = self.written_type(start, name_at, deduced)?;
        // A `const` or `constexpr` integer, or a reference to a `const`
        // one, is a constant that a template argument after it reads
        // (`S<n>`), as the lowering has it.
        let reference = self.const_reference(declared);
        if matches!(value, Value::Integer(..)) && (reference || self.top_const(declared)) {
            let declared = reference.then_some(declared);
            self.ctx.scope =
                self.sema
                    .local_constant(name_at, name.clone(), value, declared, self.ctx.scope);
            self.locals.push((name, value));
            return Ok(true);
        }
        self.declare_local(name_at, name, declared, value);
        Ok(true)
    }

    /// The type the declaration from `start` declares its name at
    /// `name_at` of: the type written, its `const` where it is written
    /// (`const int*` points to `const`, `Box<const int>` is not `const`),
    /// or with `auto` the type `deduced` is with the `const` written by
    /// it, and `const` again when `constexpr`.
    fn written_type(
        &mut self,
        start: usize,
        name_at: usize,
        deduced: Option<TypeId>,
    ) -> Result<TypeId> {
        // `constexpr` among the declaration's own specifiers, before the
        // type or after it (`int constexpr n`), which the type read drops;
        // not one inside the type (a lambda's in `decltype`).
        let constexpr = self.outermost(start, name_at).contains(&"constexpr");
        let mut p = start;
        loop {
            match self.text(p) {
                "constexpr" | "static" | "register" | "inline" => p += 1,
                "[" if self.text(p + 1) == "[" => p = self.matching(p)? + 1,
                _ => break,
            }
        }
        let t = match deduced {
            Some(t) => {
                let constant = self.outermost(p, name_at).contains(&"const");
                self.sema.qualify(t, constant, false)
            }
            None => {
                let t = Parser::type_in(&self.sema.tokens, p..name_at).ok_or(EvalError::Unknown)?;
                let ctx = self.ctx.clone();
                self.sema.resolve_type(&t, &ctx)
            }
        };
        Ok(self.sema.qualify(t, constexpr, false))
    }

    /// The tokens from `start` to `end` outside any brackets: a type's
    /// own words, without its template arguments, `decltype` operand or
    /// attributes. A `(`, `[` or `{` group is passed over whole, so what
    /// is in it (`decltype(1 < 2)`) is not read; outside those a `<` can
    /// only open template arguments, which a `>` or `>>` closes.
    fn outermost(&self, start: usize, end: usize) -> Vec<&str> {
        let mut angles = 0usize;
        let mut words = vec![];
        let mut i = start;
        while i < end {
            match self.text(i) {
                "(" | "[" | "{" => {
                    i = self.matching(i).map_or(end, |close| close + 1);
                    continue;
                }
                "<" => angles += 1,
                ">" => angles = angles.saturating_sub(1),
                ">>" => angles = angles.saturating_sub(2),
                t if angles == 0 => words.push(t),
                _ => {}
            }
            i += 1;
        }
        words
    }

    /// Whether `t` is a reference to something `const`.
    fn const_reference(&mut self, t: TypeId) -> bool {
        let c = self.sema.canonical(t);
        match *self.sema.ty(c) {
            Type::LValueReference(r) | Type::RValueReference(r) => self.top_const(r),
            _ => false,
        }
    }

    /// Whether `t` is itself `const`, not only what it points to.
    fn top_const(&mut self, t: TypeId) -> bool {
        let c = self.sema.canonical(t);
        matches!(self.sema.ty(c), Type::Qualified { constant: true, .. })
    }

    /// The local `name` the declaration naming it at `name_at` declares,
    /// of the type `declared`, holding `value`: among the names after it
    /// in its block, so it hides a parameter of its name and the typer
    /// reads its type as declared.
    fn declare_local(&mut self, name_at: usize, name: Rc<str>, declared: TypeId, value: Value) {
        self.ctx.scope = self
            .sema
            .local_variable(name_at, name.clone(), declared, self.ctx.scope);
        self.locals.push((name, value));
    }

    /// The value `old op= rhs` leaves, `op` being `=`, `+=` and the like.
    fn assigned(&mut self, op: AssignOperator, old: Value, rhs: Value) -> Result<Value> {
        let Value::Integer(a, t) = old else {
            return match op {
                AssignOperator::Assign => Ok(rhs),
                _ => Err(EvalError::Unknown),
            };
        };
        let v = match op.binary() {
            None => rhs,
            Some(binary) => {
                let b = rhs.integer().ok_or(EvalError::Unknown)?;
                let i = match binary {
                    BinaryOperator::Add => a + b,
                    BinaryOperator::Sub => a - b,
                    BinaryOperator::Mul => a * b,
                    BinaryOperator::Div if b != 0 => a / b,
                    BinaryOperator::Rem if b != 0 => a % b,
                    BinaryOperator::Shl => a.checked_shl(b as u32).unwrap_or(0),
                    BinaryOperator::Shr => a >> (b as u32).min(127),
                    BinaryOperator::BitAnd => a & b,
                    BinaryOperator::BitOr => a | b,
                    BinaryOperator::BitXor => a ^ b,
                    _ => return Err(EvalError::Unknown),
                };
                Value::Integer(i, t)
            }
        };
        Ok(self.sema.converted(v, t))
    }

    /// The values of a list's elements, separated by commas.
    fn list(&mut self, r: Tokens) -> Result<Vec<Value>> {
        let mut out = vec![];
        let mut from = r.start;
        let mut depth = 0i32;
        for i in r.clone() {
            match self.text(i) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "," if depth == 0 => {
                    out.push(self.eval(from..i)?);
                    from = i + 1;
                }
                _ => {}
            }
        }
        if from < r.end {
            out.push(self.eval(from..r.end)?);
        }
        Ok(out)
    }

    /// A local array's declaration, its `[` ... `]` just before `stop`:
    /// its elements from its initializer, the rest zero.
    fn array_declaration(
        &mut self,
        start: usize,
        p: usize,
        stop: usize,
        semi: usize,
    ) -> Result<bool> {
        let close = stop - 1;
        let mut open = close;
        let mut depth = 0i32;
        loop {
            match self.text(open) {
                "]" => depth += 1,
                "[" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            if open == p {
                return Ok(false);
            }
            open -= 1;
        }
        if open == 0 || self.sema.tokens[open - 1].kind != crate::TokenKind::Identifier {
            return Ok(false);
        }
        let name_at = open - 1;
        let Some(t) = Parser::type_in(&self.sema.tokens, p..name_at) else {
            return Ok(false);
        };
        let ctx = self.ctx.clone();
        let element = self.sema.resolve_type(&t, &ctx);
        let bound = if close > open + 1 {
            let n = self.eval(open + 1..close)?;
            Some(n.integer().ok_or(EvalError::Unknown)? as usize)
        } else {
            None
        };
        let values = match self.text(stop) {
            "=" if self.text(stop + 1) == "{" => {
                let c = self.matching(stop + 1)?;
                self.list(stop + 2..c)?
            }
            "{" => {
                let c = self.matching(stop)?;
                self.list(stop + 1..c)?
            }
            _ if stop == semi => vec![],
            _ => return Err(EvalError::Unknown),
        };
        let n = bound.unwrap_or(values.len());
        if values.len() > n {
            return Err(EvalError::Unknown);
        }
        let mut elements = vec![];
        for k in 0..n {
            let v = match values.get(k) {
                Some(v) => self.sema.convert_to(*v, element)?,
                // An element of class type with no initializer of its own
                // is value-initialized.
                None if self.sema.record_of(element).is_some() => {
                    self.sema.construct(element, &[])?
                }
                None => self.sema.convert_to(Value::Integer(0, element), element)?,
            };
            elements.push((EntityId::UNIT, v));
        }
        let ty = self.sema.intern(Type::ConstantArray {
            element,
            size: n as u64,
        });
        let value = self.sema.object_value(super::Object {
            ty,
            fields: Rc::from(elements),
        });
        let name = self.sema.tokens[name_at].text.clone();
        let element = self.written_type(start, name_at, None)?;
        let declared = self.sema.intern(Type::ConstantArray {
            element,
            size: n as u64,
        });
        self.declare_local(name_at, name, declared, value);
        Ok(true)
    }
}
