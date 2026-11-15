//! The copy and move constructors and assignments a class has without
//! one written, or with one written `= default` in its class, outside it
//! or in another unit: its bases and members copied or moved one by one,
//! or its bytes copied when that is all a copy does.

use std::collections::HashMap;

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Function, Parameter, Statement, ValueType};

use super::base_path::BasePath;
use super::body::{Result, Returns, THIS};
use super::conversions::name;
use super::{Body, Init, LowerError, Lvalue, Operand, Pending, PendingKind, ProgramLowering};
use crate::sema::{Category, Context, EntityId, EntityKind, FunctionKind, Type, TypeId};
use crate::syntax::{Definition, TypeName};

/// The binding of the object a copy or move is made from.
const THAT: &str = "that__";

impl<'p, 's> Body<'p, 's> {
    /// Whether class `def` declares a copy or move constructor or
    /// assignment or a destructor, any of which leaves it without an
    /// implicit move: a move of it copies.
    pub(crate) fn declares_copy_or_destructor(&mut self, def: EntityId) -> bool {
        for c in self.p.sema.entity(def).children.clone() {
            let EntityKind::Function(f) = self.p.sema.entity(c).kind.clone() else {
                continue;
            };
            let declared = match f.kind {
                FunctionKind::Constructor => self.copies_or_moves(c, def),
                FunctionKind::Destructor => true,
                _ => self.assigns_from_class(c, def).is_some(),
            };
            if declared {
                return true;
            }
        }
        false
    }

    /// When `f` is a copy or move assignment of class `def`: whether it
    /// moves.
    fn assigns_from_class(&mut self, f: EntityId, def: EntityId) -> Option<bool> {
        if self.p.sema.entity(f).name.as_ref() != "operator=" {
            return None;
        }
        self.special_parameter(f, def)
    }

    /// The type a copy reads a base or member of type `t` from: `const`,
    /// as the copy's `const T&` parameter makes it; a move's is not.
    fn source_type(&mut self, t: TypeId, moving: bool) -> TypeId {
        if moving {
            t
        } else {
            self.p.sema.qualify(t, true, false)
        }
    }

    /// When `f`'s one parameter is a reference to class `def`: whether
    /// it is an rvalue reference.
    pub(crate) fn special_parameter(&mut self, f: EntityId, def: EntityId) -> Option<bool> {
        let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone() else {
            return None;
        };
        let TypeName::Function(ft) = &*func.ty else {
            return None;
        };
        let required = ft.parameters.iter().filter(|p| p.default.is_none()).count();
        if ft.parameters.is_empty() || required > 1 {
            return None;
        }
        let ctx = self.p.sema.context_of(f);
        let t = self.p.sema.resolve_type(&ft.parameters[0].ty, &ctx);
        let c = self.p.sema.canonical(t);
        let (referee, moving) = match self.p.sema.ty(c).clone() {
            Type::LValueReference(r) => (r, false),
            Type::RValueReference(r) => (r, true),
            _ => return None,
        };
        (self.class_definition(referee) == Some(def)).then_some(moving)
    }

    /// Whether function `f` is defined `= default`: where it is
    /// declared, in a declaration outside its class, or in another unit.
    fn defaulted(&mut self, f: EntityId) -> bool {
        let is_default = |s: &crate::sema::Sema, g: EntityId| {
            matches!(&s.entity(g).kind,
                EntityKind::Function(func) if func.definition == Definition::Default)
        };
        if is_default(self.p.sema, f) {
            return true;
        }
        if let Some(key) = self.p.sema.signature(f) {
            for g in self.p.sema.overloads(f) {
                if g != f
                    && is_default(self.p.sema, g)
                    && self.p.sema.signature(g).as_ref() == Some(&key)
                {
                    return true;
                }
            }
        }
        self.p.defaulted_elsewhere(f)
    }

    /// When `f`, with no body here, is a special member function defined
    /// `= default`: the class and the function made for it.
    pub(crate) fn defaulted_special(&mut self, f: EntityId) -> Option<(EntityId, PendingKind)> {
        let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone() else {
            return None;
        };
        let class = self.p.sema.entity(f).parent?;
        self.p.sema.record(class)?;
        let kind = match func.kind {
            FunctionKind::Constructor => match self.special_parameter(f, class) {
                Some(moving) => PendingKind::CopyConstructor { moving },
                None if self.p.sema.parameters_of(f).is_none_or(<[_]>::is_empty) => {
                    let TypeName::Function(ft) = &*func.ty else {
                        return None;
                    };
                    if ft.parameters.iter().any(|p| p.default.is_none()) {
                        return None;
                    }
                    PendingKind::DefaultConstructor
                }
                None => return None,
            },
            FunctionKind::Destructor => PendingKind::DefaultDestructor,
            _ => PendingKind::Assignment {
                moving: self.assigns_from_class(f, class)?,
            },
        };
        self.defaulted(f).then_some((class, kind))
    }

    /// Copies (or, when `moving`, moves) the object of class type `t` at
    /// `source` into the storage at `target`, as the copy or move
    /// constructor a class has without one written does, or one written
    /// `= default`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn copy_construct(
        &mut self,
        target: Expression,
        source: Expression,
        t: TypeId,
        moving: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let def = self
            .class_definition(t)
            .ok_or_else(|| LowerError::at(at, "copying an object that is not a class object"))?;
        if self.trivially_copyable(def) {
            return self.copy_trivially(target, source, t, false, at, out);
        }
        let function = self
            .p
            .implicit(def, PendingKind::CopyConstructor { moving });
        out.push(Statement::Evaluate {
            value: Expression::new(
                K::Call {
                    function,
                    arguments: vec![target, source],
                },
                self.span(at),
            ),
        });
        Ok(())
    }

    /// Assigns the object of class type `t` at `source` (moved from,
    /// when `moving`) to the one at `target`, as the copy or move
    /// assignment a class has without one written does.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn copy_assign(
        &mut self,
        target: Expression,
        source: Expression,
        t: TypeId,
        moving: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let def = self
            .class_definition(t)
            .ok_or_else(|| LowerError::at(at, "assigning an object that is not a class object"))?;
        if self.trivially_copyable(def) {
            return self.copy_trivially(target, source, t, true, at, out);
        }
        let moving = moving && !self.declares_copy_or_destructor(def);
        let function = self.p.implicit(def, PendingKind::Assignment { moving });
        out.push(Statement::Evaluate {
            value: Expression::new(
                K::Call {
                    function,
                    arguments: vec![target, source],
                },
                self.span(at),
            ),
        });
        Ok(())
    }

    /// The direct bases of `def` with where each is in an object of it
    /// at `object`: those not virtual at their offsets, the virtual ones
    /// found through the object's tag.
    fn direct_base_places(
        &mut self,
        def: EntityId,
        object: Expression,
        at: usize,
    ) -> Result<Vec<(EntityId, TypeId, Expression)>> {
        let class = self.p.sema.type_of_entity(def);
        let bases = self.p.sema.bases(def).iter().copied().collect::<Vec<_>>();
        let flags = self.p.sema.virtual_flags(def);
        let direct = self.nonvirtual_bases(def);
        let mut out = vec![];
        for (i, b) in bases.into_iter().enumerate() {
            let bdef = self
                .class_definition(b)
                .ok_or_else(|| LowerError::at(at, "a base that is not defined"))?;
            let path = if flags.get(i).copied().unwrap_or(false) {
                self.base_path(class, b)
                    .ok_or_else(|| LowerError::at(at, "a virtual base not found"))?
            } else {
                let offset = direct
                    .iter()
                    .find(|(d, _)| *d == bdef)
                    .map(|(_, o)| *o)
                    .unwrap_or(0);
                BasePath {
                    virtual_base: None,
                    offset,
                }
            };
            let address = self.base_address(object.clone(), path, at)?;
            out.push((bdef, b, address));
        }
        Ok(out)
    }

    /// Lowers the copy or move constructor class `pending.definition`
    /// has without one written: each base and member made from the
    /// other object's.
    pub(crate) fn copy_constructor(
        p: &'p mut ProgramLowering<'s>,
        pending: &Pending,
        moving: bool,
    ) -> Result<Function> {
        let def = pending.definition;
        let at = p.sema.entity(def).at.unwrap_or(0);
        let class = p.sema.type_of_entity(def);
        let mut body = Body::new(
            p,
            Context::new(def, pending.env.clone()),
            Some(class),
            Returns::Nothing,
        );
        let category = if moving {
            Category::XValue
        } else {
            Category::LValue
        };
        let mut given: HashMap<EntityId, (Init, usize)> = HashMap::new();
        for (bdef, b, address) in body.direct_base_places(def, name(THAT), at)? {
            let b = body.source_type(b, moving);
            let op = Operand::Object(Lvalue::Memory(address), b, category);
            given.insert(bdef, (Init::Operand(op, at), at));
        }
        // The virtual bases a complete object makes, each from the other
        // object's.
        for v in body.virtual_base_order(def) {
            let vt = body.p.sema.type_of_entity(v);
            let path = body
                .base_path(class, vt)
                .ok_or_else(|| LowerError::at(at, "a virtual base not found"))?;
            let address = body.base_address(name(THAT), path, at)?;
            let vt = body.source_type(vt, moving);
            let op = Operand::Object(Lvalue::Memory(address), vt, category);
            given.insert(v, (Init::Operand(op, at), at));
        }
        for c in body.p.sema.entity(def).children.clone() {
            let EntityKind::Field(f) = body.p.sema.entity(c).kind.clone() else {
                continue;
            };
            if f.bit_width.is_some() && body.p.sema.entity(c).name.is_empty() {
                continue;
            }
            let (place, ty) = body.field_lvalue(def, c, name(THAT), at)?;
            let canonical = body.p.sema.canonical(ty);
            let op = match body.p.sema.ty(canonical).clone() {
                // A reference member is bound where the other one is.
                Type::LValueReference(r) | Type::RValueReference(r) => {
                    let pointer = body.p.sema.intern(Type::Pointer(r));
                    let address = body.load(&place, pointer, at)?;
                    Operand::Object(Lvalue::Memory(address), r, Category::LValue)
                }
                _ => Operand::Object(place, body.source_type(ty, moving), category),
            };
            given.insert(c, (Init::Operand(op, at), at));
        }
        let mut statements = vec![];
        body.member_initializations(def, &given, &mut statements)?;
        statements.push(Statement::Return {
            value: Expression::new(K::Literal(uast_semantic::Literal::Unit), Span::EMPTY),
        });
        Ok(Function {
            name: pending.name.clone(),
            parameters: vec![
                Parameter::new(THIS, ValueType::Pointer, Span::EMPTY),
                Parameter::new(THAT, ValueType::Pointer, Span::EMPTY),
            ],
            return_type: ValueType::Unit,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// Lowers the copy or move assignment class `pending.definition` has
    /// without one written: each base and member assigned from the other
    /// object's, in order; it gives the object assigned to.
    pub(crate) fn copy_assignment(
        p: &'p mut ProgramLowering<'s>,
        pending: &Pending,
        moving: bool,
    ) -> Result<Function> {
        let def = pending.definition;
        let at = p.sema.entity(def).at.unwrap_or(0);
        let class = p.sema.type_of_entity(def);
        let mut body = Body::new(
            p,
            Context::new(def, pending.env.clone()),
            Some(class),
            Returns::Nothing,
        );
        let category = if moving {
            Category::XValue
        } else {
            Category::LValue
        };
        let mut statements = vec![];
        let to = body.direct_base_places(def, name(THIS), at)?;
        let from = body.direct_base_places(def, name(THAT), at)?;
        for ((_, b, target), (_, _, source)) in to.into_iter().zip(from) {
            let left = Operand::Object(Lvalue::Memory(target), b, Category::LValue);
            let from = body.source_type(b, moving);
            let right = Operand::Object(Lvalue::Memory(source), from, category);
            body.overloaded("operator=", vec![left, right], at, &mut statements)?;
        }
        for c in body.p.sema.entity(def).children.clone() {
            let EntityKind::Field(f) = body.p.sema.entity(c).kind.clone() else {
                continue;
            };
            if f.bit_width.is_some() && body.p.sema.entity(c).name.is_empty() {
                continue;
            }
            let (target, ty) = body.field_lvalue(def, c, name(THIS), at)?;
            let (source, _) = body.field_lvalue(def, c, name(THAT), at)?;
            let canonical = body.p.sema.canonical(ty);
            match body.p.sema.ty(canonical).clone() {
                Type::LValueReference(_) | Type::RValueReference(_) => {
                    return Err(LowerError::at(
                        at,
                        "assigning an object with a reference member, which cannot be",
                    ));
                }
                Type::ConstantArray { element, .. } => {
                    let trivial = match body.class_definition(element) {
                        Some(e) => body.trivially_copyable(e),
                        None => body.p.scalar(element).is_some(),
                    };
                    if !trivial {
                        return Err(body.unsupported(at, "assigning an array of class objects"));
                    }
                    let size = body.p.size_of(ty, at)?;
                    let (to, from) = (body.address(&target), body.address(&source));
                    body.copy_bytes(to, from, size, at, &mut statements)?;
                }
                _ if body.class_definition(ty).is_some() => {
                    let left = Operand::Object(target, ty, Category::LValue);
                    let from = body.source_type(ty, moving);
                    let right = Operand::Object(source, from, category);
                    body.overloaded("operator=", vec![left, right], at, &mut statements)?;
                }
                _ => {
                    let value = body.load(&source, ty, at)?;
                    body.store(&target, ty, value, at, &mut statements)?;
                }
            }
        }
        statements.push(Statement::Return { value: name(THIS) });
        Ok(Function {
            name: pending.name.clone(),
            parameters: vec![
                Parameter::new(THIS, ValueType::Pointer, Span::EMPTY),
                Parameter::new(THAT, ValueType::Pointer, Span::EMPTY),
            ],
            return_type: ValueType::Pointer,
            body: statements,
            span: Span::EMPTY,
        })
    }
}
