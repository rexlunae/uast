//! Functions as values: a function's name where a pointer to a function
//! or a reference to one is initialized gives its address, and a call
//! through such a pointer calls the function it holds.

use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Statement, ValueType};

use super::body::Result;
use super::conversions::{address_of_binding, name};
use super::{Body, LowerError, Lvalue, Operand};
use crate::sema::{Arg, Category, EntityId, Env, Type, TypeId};

impl Body<'_, '_> {
    /// The address of function `f` for template arguments `env`: the
    /// function as a value.
    pub(crate) fn function_address(
        &mut self,
        f: EntityId,
        env: Option<Rc<Env>>,
        at: usize,
    ) -> Result<Expression> {
        let name = match self.p.sema.with_body(f) {
            Some(def) => {
                let env = self.definition_env(f, def, env);
                self.p.function(def, env)?
            }
            None => match self.p.linked_function(f)? {
                Some(name) => name,
                None => {
                    let spelled = self.p.sema.qualified_spelling(f);
                    let mut e = LowerError::at(
                        at,
                        format!(
                            "takes the address of `{spelled}`, which is declared but not defined here"
                        ),
                    );
                    e.undefined = Some(spelled);
                    return Err(e);
                }
            },
        };
        Ok(Expression::new(K::FunctionAddress { name }, self.span(at)))
    }

    /// The functions an operand names, as the pointer or reference of
    /// type `target` takes them: the address of the one of its type.
    pub(crate) fn overload_for(
        &mut self,
        candidates: &[EntityId],
        explicit: Option<&[Arg]>,
        target: TypeId,
        at: usize,
    ) -> Result<Option<(Expression, TypeId)>> {
        let Some(want) = self.p.sema.function_target(target) else {
            return Ok(None);
        };
        let Some((f, env)) = self.p.sema.resolve_overloaded(candidates, explicit, target) else {
            return Err(LowerError::at(
                at,
                "no function of this name has the type of the pointer or reference it initializes",
            ));
        };
        let address = self.function_address(f, env, at)?;
        let pointer = self.p.sema.intern(Type::Pointer(want));
        Ok(Some((address, pointer)))
    }

    /// The address of the one function an operand names, with no target
    /// to choose among several: `&f`, or `f` as a value.
    ///
    /// A template named with its arguments as written, as
    /// `&T::MpVarint<false>` is, is that specialization: its arguments
    /// are not left to be deduced, so its address is taken as it stands.
    pub(crate) fn sole_function(
        &mut self,
        candidates: &[EntityId],
        explicit: Option<&[Arg]>,
        at: usize,
    ) -> Result<(Expression, TypeId)> {
        let [f] = candidates else {
            return Err(self.unsupported(
                at,
                "the address of an overloaded function without a type to choose by",
            ));
        };
        let is_template = self.p.sema.parameters_of(*f).is_some_and(|p| !p.is_empty());
        if is_template && explicit.is_none() {
            return Err(self.unsupported(
                at,
                "the address of a function template without a type to deduce it by",
            ));
        }
        let f = *f;
        // A specialization's arguments as written build its environment;
        // a plain function's are its own. The arguments are bound as the
        // declaration's parameters name them, without a call's argument
        // types to deduce the rest from: the name already says which one.
        // A parameter they do not reach still takes its default, and a
        // default that does not substitute still leaves no specialization,
        // as when the name is one of several and the target chooses.
        let env = match explicit {
            Some(explicit) => match self.p.sema.bind_explicit(f, explicit) {
                Some(env) => env,
                None => {
                    return Err(LowerError::at(
                        at,
                        "the arguments written do not name a specialization of this function",
                    ));
                }
            },
            None => self.p.sema.env_of(f),
        };
        let t = self
            .p
            .sema
            .function_type_of(f, env.clone())
            .ok_or_else(|| LowerError::at(at, "a function without a function type"))?;
        let address = self.function_address(f, env, at)?;
        let pointer = self.p.sema.intern(Type::Pointer(t));
        Ok((address, pointer))
    }

    /// The function type a call's callee holds when it is a pointer to a
    /// function or a function itself, with the address called.
    pub(crate) fn called_address(
        &mut self,
        callee: Operand,
        at: usize,
    ) -> Result<Option<(Expression, TypeId)>> {
        let (address, t) = match callee {
            Operand::Object(place, t, _) => {
                let c = self.p.sema.canonical(t);
                let u = self.p.sema.unqualified(c);
                if matches!(self.p.sema.ty(u), Type::Function { .. }) {
                    (self.address(&place), u)
                } else {
                    let (e, t) = self.value(Operand::Object(place, t, Category::LValue), at)?;
                    (e, t)
                }
            }
            Operand::Value(e, t) => (e, t),
            _ => return Ok(None),
        };
        let Some(function) = self.p.sema.function_target(t) else {
            return Ok(None);
        };
        Ok(Some((address, function)))
    }

    /// A call through the address of a function of type `function`.
    pub(crate) fn call_address(
        &mut self,
        address: Expression,
        function: TypeId,
        args: Vec<Operand>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let Type::Function {
            result,
            parameters,
            variadic,
        } = self.p.sema.ty(function).clone()
        else {
            return Err(LowerError::at(
                at,
                "a call of something that is not a function",
            ));
        };
        if args.len() < parameters.len() || (args.len() > parameters.len() && !variadic) {
            return Err(LowerError::at(
                at,
                "a call through a pointer with another number of arguments than its type has parameters",
            ));
        }
        // The callee is read before the arguments are evaluated.
        let callee = self.kept(address, ValueType::Pointer, out);
        let mut arguments = vec![];
        let void = self.void_type();
        let class_result = !self.p.is_void(result) && self.p.is_class(result);
        let mut result_object = None;
        if class_result {
            let storage = self.p.storage(result, at)?;
            let b = self.temporary();
            out.push(Statement::Let {
                name: b.clone(),
                value_type: Some(storage),
                value: Expression::new(K::Zero(storage), Span::EMPTY),
                span: self.span(at),
            });
            arguments.push(address_of_binding(&b));
            result_object = Some(b);
        }
        let mut args = args.into_iter();
        for pt in parameters.iter() {
            let a = args.next().expect("counted above");
            arguments.push(self.argument(a, *pt, at, out)?);
        }
        for a in args {
            let t = self.vararg_type(&a, at)?;
            arguments.push(self.argument(a, t, at, out)?);
        }
        // A class result is made in the object passed first; a reference
        // is its referee's address.
        let c = self.p.sema.canonical(result);
        let return_type = if self.p.is_void(result) || class_result {
            ValueType::Unit
        } else if matches!(
            self.p.sema.ty(c),
            Type::LValueReference(_) | Type::RValueReference(_)
        ) {
            ValueType::Pointer
        } else {
            self.scalar_of(result, at)?
        };
        let call = Expression::new(
            K::CallAddress {
                address: Box::new(callee),
                arguments,
                return_type,
            },
            self.span(at),
        );
        if self.p.is_void(result) {
            out.push(Statement::Evaluate { value: call });
            return Ok(Operand::Value(
                Expression::new(K::Literal(uast_semantic::Literal::Unit), Span::EMPTY),
                void,
            ));
        }
        if let Some(b) = result_object {
            out.push(Statement::Evaluate { value: call });
            self.temporary_made(address_of_binding(&b), result);
            return Ok(Operand::Object(
                Lvalue::Memory(address_of_binding(&b)),
                result,
                Category::PRValue,
            ));
        }
        let t = self.temporary();
        match self.p.sema.ty(c).clone() {
            Type::LValueReference(referee) | Type::RValueReference(referee) => {
                let category = if matches!(self.p.sema.ty(c), Type::LValueReference(_)) {
                    Category::LValue
                } else {
                    Category::XValue
                };
                out.push(Statement::Let {
                    name: t.clone(),
                    value_type: Some(ValueType::Pointer),
                    value: call,
                    span: self.span(at),
                });
                Ok(Operand::Object(Lvalue::Memory(name(&t)), referee, category))
            }
            _ => {
                out.push(Statement::Let {
                    name: t.clone(),
                    value_type: Some(return_type),
                    value: call,
                    span: self.span(at),
                });
                let bare = self.bare(result);
                Ok(Operand::Value(name(&t), bare))
            }
        }
    }
}
