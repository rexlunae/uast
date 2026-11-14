use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Function, Literal, Parameter, Statement, ValueType,
};

pub(crate) use super::jump::Jump;
pub(crate) use super::returns::Returns;
use super::{Local, LowerError, Pending, PendingKind, ProgramLowering, Storage};
use crate::sema::{Context, EntityId, EntityKind, FunctionKind, Type, TypeId};
use crate::syntax::{Definition, TypeName};

pub(crate) type Result<T> = std::result::Result<T, LowerError>;

/// One function's body being lowered.
pub(crate) struct Body<'p, 's> {
    pub(crate) p: &'p mut ProgramLowering<'s>,
    /// Where its names are looked up, with its template arguments.
    pub(crate) ctx: Context,
    /// The locals in scope, the innermost block's last.
    pub(crate) scopes: Vec<Vec<Local>>,
    /// The class a member function runs on; `this` is its binding.
    pub(crate) this: Option<TypeId>,
    pub(crate) returns: Returns,
    /// The loops and switches around the statement being lowered.
    pub(crate) jumps: Vec<Jump>,
    /// How many bindings and labels have been made.
    counter: usize,
    /// The token being read, and the end of the range being read.
    pub(crate) pos: usize,
    pub(crate) end: usize,
}

/// The binding of the address a class result is built at.
pub(crate) const RESULT: &str = "result__";
/// The binding of the object a member function runs on.
pub(crate) const THIS: &str = "this__";

impl<'p, 's> Body<'p, 's> {
    /// Lowers a function's body.
    pub(crate) fn function(p: &'p mut ProgramLowering<'s>, pending: &Pending) -> Result<Function> {
        if pending.kind == PendingKind::DefaultConstructor {
            return Self::default_constructor(p, pending);
        }
        let def = pending.definition;
        let at = p.sema.entity(def).at.unwrap_or(0);
        let EntityKind::Function(func) = p.sema.entity(def).kind.clone() else {
            return Err(LowerError::at(at, "not a function"));
        };
        let Definition::Body(tokens) = func.definition.clone() else {
            return Err(LowerError::at(at, "a function without a body"));
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return Err(LowerError::at(at, "a function without a function type"));
        };
        let ctx = Context::new(def, pending.env.clone());
        let member = matches!(
            func.kind,
            FunctionKind::Method
                | FunctionKind::Constructor
                | FunctionKind::Destructor
                | FunctionKind::Conversion
        ) && !func.is_static;
        let this = if member {
            let class = p
                .sema
                .entity(def)
                .parent
                .filter(|c| p.sema.record(*c).is_some())
                .ok_or_else(|| LowerError::at(at, "a member function outside its class"))?;
            Some(p.sema.type_of_entity(class))
        } else {
            None
        };
        let returns = match func.kind {
            FunctionKind::Constructor | FunctionKind::Destructor => Returns::Nothing,
            _ => {
                let t = p.sema.resolve_type(&ft.result, &ctx);
                let c = p.sema.canonical(t);
                match p.sema.ty(c).clone() {
                    Type::LValueReference(r) | Type::RValueReference(r) => Returns::Reference(r),
                    _ if p.is_void(t) => Returns::Nothing,
                    _ if p.is_class(t) => Returns::Object(t),
                    _ => Returns::Value(t),
                }
            }
        };
        let mut body = Body {
            p,
            ctx,
            scopes: vec![vec![]],
            this,
            returns,
            jumps: vec![],
            counter: 0,
            pos: tokens.start,
            end: tokens.end,
        };
        let mut parameters = vec![];
        if this.is_some() {
            parameters.push(Parameter::new(THIS, ValueType::Pointer, Span::EMPTY));
        }
        if let Returns::Object(_) = returns {
            parameters.push(Parameter::new(RESULT, ValueType::Pointer, Span::EMPTY));
        }
        for parameter in &ft.parameters {
            if matches!(parameter.ty, TypeName::Pack(_)) {
                return Err(LowerError::at(at, "a parameter pack"));
            }
            let t = body.p.sema.resolve_type(&parameter.ty, &body.ctx);
            let name: Rc<str> = parameter
                .name
                .clone()
                .unwrap_or_else(|| Rc::from("unnamed"));
            let binding = body.binding(&name);
            let (ty, storage, vt) = body.parameter_kind(t, at)?;
            parameters.push(Parameter::new(binding.clone(), vt, Span::EMPTY));
            if parameter.name.is_some() {
                body.declare(Local {
                    name,
                    binding,
                    ty,
                    storage,
                });
            }
        }
        if ft.variadic {
            return Err(LowerError::at(at, "a variadic function"));
        }
        let mut statements = vec![];
        let open = if func.kind == FunctionKind::Constructor {
            body.constructor_initializers(tokens.start, &mut statements)?
        } else {
            tokens.start
        };
        if body.text(open) != "{" {
            return Err(body.unsupported(open, "this kind of function body"));
        }
        let close = body.matching(open)?;
        if body.text(tokens.start) == "try" || close + 1 != tokens.end {
            return Err(LowerError::at(tokens.start, "a function-try-block"));
        }
        body.block(open, close, &mut statements)?;
        let return_type = match returns {
            Returns::Nothing | Returns::Object(_) => ValueType::Unit,
            Returns::Reference(_) => ValueType::Pointer,
            Returns::Value(t) => body
                .p
                .scalar(t)
                .ok_or_else(|| LowerError::at(at, "a result that is not a scalar"))?,
        };
        // Running off the end: `main` returns 0, a function returning
        // nothing returns, and another function cannot.
        let is_main = body.p.sema.entity(def).name.as_ref() == "main"
            && body.p.sema.entity(def).parent == Some(EntityId::UNIT);
        let last = match return_type {
            ValueType::Unit => Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
            vt if is_main => super::conversions::constant(0, vt, at)?,
            vt => Expression::new(K::Zero(vt), Span::EMPTY),
        };
        statements.push(Statement::Return { value: last });
        Ok(Function {
            name: pending.name.clone(),
            parameters,
            return_type,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// Lowers the default constructor a class has without one written.
    fn default_constructor(p: &'p mut ProgramLowering<'s>, pending: &Pending) -> Result<Function> {
        let def = pending.definition;
        let class = p.sema.type_of_entity(def);
        let mut body = Body {
            p,
            ctx: Context::new(def, pending.env.clone()),
            scopes: vec![vec![]],
            this: Some(class),
            returns: Returns::Nothing,
            jumps: vec![],
            counter: 0,
            pos: 0,
            end: 0,
        };
        let mut statements = vec![];
        body.member_initializations(def, &std::collections::HashMap::new(), &mut statements)?;
        statements.push(Statement::Return {
            value: Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
        });
        Ok(Function {
            name: pending.name.clone(),
            parameters: vec![Parameter::new(THIS, ValueType::Pointer, Span::EMPTY)],
            return_type: ValueType::Unit,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// How a parameter of type `t` is held: its type without a reference,
    /// its storage and the value type passed.
    fn parameter_kind(&mut self, t: TypeId, at: usize) -> Result<(TypeId, Storage, ValueType)> {
        let c = self.p.sema.canonical(t);
        match self.p.sema.ty(c).clone() {
            Type::LValueReference(r) | Type::RValueReference(r) => {
                Ok((r, Storage::Indirect, ValueType::Pointer))
            }
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                let p = self.p.sema.intern(Type::Pointer(element));
                Ok((p, Storage::Value, ValueType::Pointer))
            }
            _ if self.p.is_class(t) => Ok((t, Storage::Indirect, ValueType::Pointer)),
            _ => match self.p.scalar(t) {
                Some(vt) => Ok((t, Storage::Value, vt)),
                None => {
                    let spelled = self.p.sema.spelling(t);
                    Err(LowerError::at(
                        at,
                        format!("a parameter of type `{spelled}`, which has no lowering yet"),
                    ))
                }
            },
        }
    }

    // ---- tokens ----

    pub(crate) fn text(&self, i: usize) -> &str {
        self.p.sema.tokens.get(i).map_or("", |t| &*t.text)
    }

    /// The text of the token being read, or nothing at the range's end.
    pub(crate) fn peek(&self) -> &str {
        if self.pos < self.end {
            self.text(self.pos)
        } else {
            ""
        }
    }

    pub(crate) fn peek_at(&self, n: usize) -> &str {
        if self.pos + n < self.end {
            self.text(self.pos + n)
        } else {
            ""
        }
    }

    pub(crate) fn at(&self, t: &str) -> bool {
        self.peek() == t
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
            Err(self.error(&format!("expected `{t}`")))
        }
    }

    /// An error at the token being read.
    pub(crate) fn error(&self, message: &str) -> LowerError {
        let found = if self.pos < self.end {
            format!("`{}`", self.text(self.pos))
        } else {
            "the end".into()
        };
        LowerError::at(self.pos, format!("{message}, found {found}"))
    }

    /// An error for a construct with no lowering yet.
    pub(crate) fn unsupported(&self, at: usize, what: &str) -> LowerError {
        LowerError::at(at, format!("{what} has no lowering yet"))
    }

    /// The index of the bracket closing the one at `open`.
    pub(crate) fn matching(&self, open: usize) -> Result<usize> {
        let mut depth = 0i32;
        for i in open..self.p.sema.tokens.len() {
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
        Err(LowerError::at(open, "an unclosed bracket"))
    }

    /// The first `t` at bracket depth 0 in `from..end`.
    pub(crate) fn find_from(&self, t: &str, from: usize, end: usize) -> Result<usize> {
        let mut depth = 0i32;
        for i in from..end {
            match self.text(i) {
                x if x == t && depth == 0 => return Ok(i),
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
        }
        Err(LowerError::at(from, format!("expected `{t}`")))
    }

    // ---- locals ----

    /// A binding name for a local named `name`, unique in the function.
    pub(crate) fn binding(&mut self, name: &str) -> String {
        self.counter += 1;
        format!("{name}__{}", self.counter)
    }

    /// A binding for a value the lowering keeps.
    pub(crate) fn temporary(&mut self) -> String {
        self.binding("t")
    }

    pub(crate) fn declare(&mut self, local: Local) {
        self.scopes
            .last_mut()
            .expect("a function has a scope")
            .push(local);
    }

    /// The local in scope named `name`.
    pub(crate) fn local(&self, name: &str) -> Option<&Local> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|s| s.iter().rev())
            .find(|l| &*l.name == name)
    }

    pub(crate) fn span(&self, at: usize) -> Span {
        Span {
            start: at as u64,
            end: at as u64 + 1,
        }
    }
}
