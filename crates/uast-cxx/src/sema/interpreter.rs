//! Constant functions run: `std::bit_ceil(n)`, `base::bits::BitWidth(x)`,
//! their parameters bound to the arguments' values and their statements
//! followed.

use std::rc::Rc;

use super::{
    Arg, Builtin, Category, Context, EntityId, EntityKind, Env, EvalError, Evaluator, Flow, Sema,
    Type, TypeId, Value,
};
use crate::Parser;
use crate::syntax::{Definition, Tokens, TypeName};

type Result<T> = std::result::Result<T, EvalError>;

/// Clang's limits on constant evaluation (`-fconstexpr-depth` and
/// `-fconstexpr-steps`): a program that compiles stays within them, and
/// one that does not is not a constant.
const DEPTH: usize = 512;
const STEPS: usize = 1_048_576;

/// Runs one call of a constant function.
pub(crate) struct Interpreter<'s> {
    sema: &'s mut Sema,
    ctx: Context,
    /// Parameters and locals by name, the latest last.
    locals: Vec<(Rc<str>, Value)>,
    steps: usize,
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
        _ctx: &Context,
    ) -> Result<Value> {
        let mut args = vec![];
        for v in values {
            let t = match v {
                Value::Integer(_, t) => *t,
                Value::Null => self.intern(Type::Builtin(Builtin::NullPtr)),
                Value::Address(_) => return Err(EvalError::Unknown),
            };
            args.push((t, Category::PRValue));
        }
        let (f, result, env) = self.choose_with_env(candidates, explicit, &args)?;
        if self.calls >= DEPTH {
            return Err(EvalError::Unknown);
        }
        self.calls += 1;
        let v = self.run_function(f, result, env, values);
        self.calls -= 1;
        v
    }

    /// The declaration of `f` with its body: `f`, or one of its
    /// redeclarations with as many parameters.
    fn with_body(&mut self, f: EntityId) -> Option<EntityId> {
        let has_body = |s: &Sema, g: EntityId| match &s.entity(g).kind {
            EntityKind::Function(func) => matches!(func.definition, Definition::Body(_)),
            _ => false,
        };
        if has_body(self, f) {
            return Some(f);
        }
        let count = |s: &Sema, g: EntityId| match &s.entity(g).kind {
            EntityKind::Function(func) => match &*func.ty {
                TypeName::Function(ft) => Some(ft.parameters.len()),
                _ => None,
            },
            _ => None,
        };
        let n = count(self, f);
        self.overloads(f)
            .into_iter()
            .find(|g| *g != f && has_body(self, *g) && count(self, *g) == n)
    }

    fn run_function(
        &mut self,
        f: EntityId,
        result: TypeId,
        env: Option<Rc<Env>>,
        values: &[Value],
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
        let mut locals = vec![];
        for (i, p) in ft.parameters.iter().enumerate() {
            if matches!(p.ty, TypeName::Pack(_)) {
                return Err(EvalError::Unknown);
            }
            let pt = self.resolve_type(&p.ty, &ctx);
            let v = match values.get(i) {
                Some(v) => *v,
                None => match &p.default {
                    Some(d) => self.evaluate(d.clone(), &ctx)?,
                    None => return Err(EvalError::Unknown),
                },
            };
            let v = self.converted(v, pt);
            if let Some(n) = &p.name {
                locals.push((n.clone(), v));
            }
        }
        let mut it = Interpreter {
            sema: self,
            ctx,
            locals,
            steps: 0,
        };
        match it.block(body.start, body.end - 1)? {
            Flow::Return(v) => Ok(self.converted(v, result)),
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
        Ok(flow)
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
                    match self.statement(close + 1, after)?.0 {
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
                    match self.statement(pos + 1, body_end)?.0 {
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
            "switch" | "goto" | "using" | "typedef" | "try" | "throw" => Err(EvalError::Unknown),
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
            self.statement(then_start, then_end)?.0
        } else if after > then_end {
            self.statement(then_end + 1, after)?.0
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
        let mark = self.locals.len();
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
            match self.statement(close + 1, after)?.0 {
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
        self.locals.truncate(mark);
        Ok((flow, after))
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
            let (op, at) = match (self.text(start), self.text(start + 1)) {
                (o @ ("++" | "--"), _) => (o.to_string(), start + 1),
                (_, o @ ("++" | "--")) => (o.to_string(), start),
                _ => (String::new(), start),
            };
            if !op.is_empty()
                && let Some(k) = self.local_at(at)
            {
                let (name, v) = self.locals[k].clone();
                let Value::Integer(i, t) = v else {
                    return Err(EvalError::Unknown);
                };
                let i = if op == "++" { i + 1 } else { i - 1 };
                let v = self.sema.converted(Value::Integer(i, t), t);
                self.locals[k] = (name, v);
                return Ok(());
            }
        }
        // `i = e`, `i += e`, ...
        if let Some(k) = self.local_at(start) {
            let op = self.text(start + 1).to_string();
            if op.ends_with('=') && !matches!(op.as_str(), "==" | "!=" | "<=" | ">=") {
                let rhs = self.eval(start + 2..semi)?;
                let (name, old) = self.locals[k].clone();
                let Value::Integer(a, t) = old else {
                    return Err(EvalError::Unknown);
                };
                let v = if op == "=" {
                    rhs
                } else {
                    let b = rhs.integer().ok_or(EvalError::Unknown)?;
                    let i = match &op[..op.len() - 1] {
                        "+" => a + b,
                        "-" => a - b,
                        "*" => a * b,
                        "/" if b != 0 => a / b,
                        "%" if b != 0 => a % b,
                        "<<" => a.checked_shl(b as u32).unwrap_or(0),
                        ">>" => a >> (b as u32).min(127),
                        "&" => a & b,
                        "|" => a | b,
                        "^" => a ^ b,
                        _ => return Err(EvalError::Unknown),
                    };
                    Value::Integer(i, t)
                };
                let v = self.sema.converted(v, t);
                self.locals[k] = (name, v);
                return Ok(());
            }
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
            Some(t) => self.sema.converted(value, t),
            None => value,
        };
        let name = self.sema.tokens[name_at].text.clone();
        self.locals.push((name, value));
        Ok(true)
    }
}
