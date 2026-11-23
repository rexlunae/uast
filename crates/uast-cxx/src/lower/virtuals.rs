//! Virtual functions. Each object of a class with virtual functions holds,
//! where the class's layout puts its table pointer, a tag naming the
//! complete object's class and where in it this part lies. A virtual call
//! goes through a dispatcher made for the function called: it reads the
//! tag and calls the final overrider in the complete object's class, its
//! `this` adjusted. The dispatchers are made once every function the
//! program reaches is lowered, so that they know every class whose
//! objects it makes.

use uast_core::{ByteOrder, Span};
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Function, Literal, Parameter, Statement, ValueType,
};

use super::body::{RESULT, Result, Returns, THIS};
use super::conversions::{address_integer, binary, constant, name, offset_integer};
use super::{Body, LowerError, ProgramLowering};
use crate::sema::{EntityId, EntityKind, FunctionKind, Type, TypeId};
use crate::syntax::TypeName;

impl ProgramLowering<'_> {
    /// The tag the part at `offset` of a complete `def` holds.
    pub(crate) fn tag(&mut self, def: EntityId, offset: u64) -> u64 {
        let unit = self.unit;
        match self.whole_tags.get(&(unit, def, offset)) {
            Some(&number) => number,
            None => self.push_tag(super::tag::Tag {
                unit,
                complete: def,
                offset,
                behaving: def,
                behaving_offset: 0,
                virtual_bases: vec![],
                subobjects: vec![],
            }),
        }
    }

    /// Keeps `tag` as the next tag, giving its number, and where its
    /// complete object's class is the one that behaves, as the tag of its
    /// part, if that part has none yet.
    pub(crate) fn push_tag(&mut self, tag: super::tag::Tag) -> u64 {
        self.tags.push(tag);
        let number = self.tags.len() as u64;
        let tag = &self.tags[number as usize - 1];
        if tag.behaving == tag.complete && tag.behaving_offset == 0 {
            self.whole_tags
                .entry((tag.unit, tag.complete, tag.offset))
                .or_insert(number);
        }
        number
    }

    /// The name of the dispatcher of virtual function `f`; when
    /// `deleting` (`f` a destructor), the one that also frees the complete
    /// object, as `delete` does.
    pub(crate) fn dispatcher(&mut self, f: EntityId, deleting: bool) -> String {
        let unit = self.unit;
        if let Some(&at) = self.dispatcher_at.get(&(unit, f, deleting)) {
            return self.dispatchers[at].3.clone();
        }
        let kind = if deleting { "delete" } else { "virtual" };
        let spelled = format!("{kind} {}", self.sema.qualified_spelling(f));
        let name = self.fresh(&spelled);
        self.dispatcher_at
            .insert((unit, f, deleting), self.dispatchers.len());
        self.dispatchers.push((unit, f, deleting, name.clone()));
        name
    }
}

impl Body<'_, '_> {
    /// Whether `f` is a virtual function: declared so, or overriding one.
    pub(crate) fn is_virtual(&mut self, f: EntityId) -> bool {
        let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone() else {
            return false;
        };
        if func.is_static || func.kind == FunctionKind::Constructor {
            return false;
        }
        if func.is_virtual {
            return true;
        }
        let Some(class) = self.p.sema.entity(f).parent else {
            return false;
        };
        if self.p.sema.record(class).is_none() {
            return false;
        }
        for b in self.p.sema.bases(class).iter().copied().collect::<Vec<_>>() {
            if let Some(bdef) = self.class_definition(b)
                && self.overridden_in(bdef, f)
            {
                return true;
            }
        }
        false
    }

    /// Whether `def` or a class it derives from declares a virtual
    /// function `f` overrides.
    fn overridden_in(&mut self, def: EntityId, f: EntityId) -> bool {
        let children = self.p.sema.entity(def).children.clone();
        for g in children {
            if self.overrides(f, g) && self.is_virtual(g) {
                return true;
            }
        }
        for b in self.p.sema.bases(def).iter().copied().collect::<Vec<_>>() {
            if let Some(bdef) = self.class_definition(b)
                && self.overridden_in(bdef, f)
            {
                return true;
            }
        }
        false
    }

    /// Whether member function `f` would override `g`: both destructors,
    /// or of one name, one list of parameter types and the same `const`,
    /// `volatile` and reference qualifiers.
    fn overrides(&mut self, f: EntityId, g: EntityId) -> bool {
        let (EntityKind::Function(ff), EntityKind::Function(gf)) = (
            self.p.sema.entity(f).kind.clone(),
            self.p.sema.entity(g).kind.clone(),
        ) else {
            return false;
        };
        if ff.kind == FunctionKind::Destructor || gf.kind == FunctionKind::Destructor {
            return ff.kind == gf.kind;
        }
        if self.p.sema.entity(f).name != self.p.sema.entity(g).name {
            return false;
        }
        let (TypeName::Function(ft), TypeName::Function(gt)) = (&*ff.ty, &*gf.ty) else {
            return false;
        };
        if ft.qualifiers != gt.qualifiers || ft.reference != gt.reference {
            return false;
        }
        self.parameter_types(f) == self.parameter_types(g)
    }

    /// The types of `f`'s parameters, without their top-level qualifiers.
    pub(crate) fn parameter_types(&mut self, f: EntityId) -> Option<Vec<TypeId>> {
        let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone() else {
            return None;
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return None;
        };
        let ctx = self.p.sema.context_of(f);
        let mut types = vec![];
        for p in &ft.parameters {
            let t = self.p.sema.resolve_type(&p.ty, &ctx);
            let c = self.p.sema.canonical(t);
            types.push(self.p.sema.unqualified(c));
        }
        Some(types)
    }

    /// The final overriders of virtual function `f` for the subobject
    /// `target` (its class and offset in the complete `complete`), as
    /// seen from the subobject of class `def` at `def_offset`: each with
    /// where its class's subobject is. `None` when the `def` there does
    /// not hold that subobject.
    fn overriders_of(
        &mut self,
        complete: EntityId,
        def: EntityId,
        def_offset: u64,
        target: (EntityId, u64),
        f: EntityId,
        at: usize,
    ) -> Result<Option<Vec<(EntityId, u64)>>> {
        let mut holds = def == target.0 && def_offset == target.1;
        let mut found: Vec<(EntityId, u64)> = vec![];
        let bases = self.p.sema.bases(def).iter().copied().collect::<Vec<_>>();
        let flags = self.p.sema.virtual_flags(def);
        let direct = self.nonvirtual_bases(def);
        for (i, b) in bases.into_iter().enumerate() {
            let Some(bdef) = self.class_definition(b) else {
                continue;
            };
            // A base not virtual is where its layout puts it in `def`; a
            // virtual one, the one instance the complete object has.
            let offset = if flags.get(i).copied().unwrap_or(false) {
                self.virtual_base_offset(complete, bdef, at)?
            } else {
                match direct.iter().find(|(d, _)| *d == bdef) {
                    Some((_, o)) => def_offset + o,
                    None => continue,
                }
            };
            if let Some(more) = self.overriders_of(complete, bdef, offset, target, f, at)? {
                holds = true;
                for g in more {
                    if !found.contains(&g) {
                        found.push(g);
                    }
                }
            }
        }
        if !holds {
            return Ok(None);
        }
        let children = self.p.sema.entity(def).children.clone();
        for g in children {
            if g == f || self.overrides(f, g) {
                return Ok(Some(vec![(g, def_offset)]));
            }
        }
        Ok(Some(found))
    }

    /// The function a `behaving` at `behaving_offset` of a complete
    /// `complete` runs for a call of virtual function `f` on its
    /// subobject `target`, and where that function's class's subobject
    /// is: the overrider nearest the subobject on the bases between
    /// them; of overriders on several paths to a virtual base, the one
    /// whose class derives from the others'.
    fn final_overrider(
        &mut self,
        complete: EntityId,
        behaving: EntityId,
        behaving_offset: u64,
        target: (EntityId, u64),
        f: EntityId,
        at: usize,
    ) -> Result<Option<(EntityId, u64)>> {
        let Some(found) = self.overriders_of(complete, behaving, behaving_offset, target, f, at)?
        else {
            return Ok(None);
        };
        let owner = |this: &mut Self, g: EntityId| {
            let o = this.p.sema.entity(g).parent.unwrap_or(behaving);
            this.p.sema.type_of_entity(o)
        };
        for &(g, offset) in &found {
            let og = owner(self, g);
            let mut dominates = true;
            for &(h, _) in &found {
                let oh = owner(self, h);
                if h != g && self.base_path(og, oh).is_none() {
                    dominates = false;
                }
            }
            if dominates {
                return Ok(Some((g, offset)));
            }
        }
        Ok(found.first().copied())
    }

    /// The parts of a `def` at `offset` that hold a tag: itself and the
    /// bases, when their class has virtual functions, with their offsets.
    fn tagged_parts(&mut self, def: EntityId, offset: u64, at: usize) -> Result<Vec<u64>> {
        let layout = self
            .p
            .sema
            .layout(def)
            .ok_or_else(|| LowerError::at(at, "a class with no layout"))?;
        if !layout.virtual_bases.is_empty() {
            return Err(self.unsupported(at, "a class with virtual bases"));
        }
        let mut parts = vec![];
        if layout.dynamic {
            parts.push(offset);
        }
        for (b, o) in layout.bases.clone() {
            for part in self.tagged_parts(b, offset + o, at)? {
                if !parts.contains(&part) {
                    parts.push(part);
                }
            }
        }
        Ok(parts)
    }

    /// Writes the tags of a complete `def` at `address`: what its
    /// constructor does once its bases are made, and its destructor first.
    pub(crate) fn set_tags(
        &mut self,
        def: EntityId,
        address: Expression,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if self.has_virtual_bases(def) {
            return self.set_context_tags(def, address, at, out);
        }
        for offset in self.tagged_parts(def, 0, at)? {
            let tag = self.p.tag(def, offset);
            out.push(Statement::Store {
                address: self.at_offset(address.clone(), offset, at)?,
                value: constant(i128::from(tag), address_integer(), at)?,
                order: Some(ByteOrder::Little),
            });
        }
        Ok(())
    }

    /// Reads the tags of the object of class `def` at `address` into
    /// bindings, and the statements writing them back.
    pub(crate) fn saved_tags(
        &mut self,
        def: EntityId,
        address: Expression,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Vec<Statement>> {
        let mut restore = vec![];
        for offset in self.tagged_parts(def, 0, at)? {
            let slot = self.at_offset(address.clone(), offset, at)?;
            let saved = self.temporary();
            out.push(Statement::Let {
                name: saved.clone(),
                value_type: Some(address_integer()),
                value: Expression::new(
                    K::Load {
                        value_type: address_integer(),
                        address: Box::new(slot.clone()),
                        order: Some(ByteOrder::Little),
                    },
                    Span::EMPTY,
                ),
                span: Span::EMPTY,
            });
            restore.push(Statement::Store {
                address: slot,
                value: name(&saved),
                order: Some(ByteOrder::Little),
            });
        }
        Ok(restore)
    }

    /// The virtual destructor objects of class `def` are destroyed
    /// through, when theirs is virtual: its own, or the one of the class
    /// it derives from that declares it, with that class.
    pub(crate) fn virtual_destructor(&mut self, def: EntityId) -> Option<(EntityId, EntityId)> {
        let children = self.p.sema.entity(def).children.clone();
        for c in children {
            if let EntityKind::Function(f) = self.p.sema.entity(c).kind.clone()
                && f.kind == FunctionKind::Destructor
            {
                return self.is_virtual(c).then_some((c, def));
            }
        }
        for b in self.p.sema.bases(def).iter().copied().collect::<Vec<_>>() {
            if let Some(bdef) = self.class_definition(b)
                && let Some(found) = self.virtual_destructor(bdef)
            {
                return Some(found);
            }
        }
        None
    }

    /// Calls the dispatcher of the virtual destructor of the object of
    /// class type `t` at `address`, which `delete` frees after when
    /// `deleting`; whether `t`'s destructor is virtual.
    pub(crate) fn destroy_virtually(
        &mut self,
        address: Expression,
        t: TypeId,
        deleting: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<bool> {
        let Some(def) = self.class_definition(t) else {
            return Ok(false);
        };
        let Some((destructor, owner)) = self.virtual_destructor(def) else {
            return Ok(false);
        };
        let owner_type = self.p.sema.type_of_entity(owner);
        let this = match self.base_path(t, owner_type) {
            Some(path) => self.base_address(address, path, at)?,
            None => address,
        };
        let function = self.p.dispatcher(destructor, deleting);
        out.push(Statement::Evaluate {
            value: Expression::new(
                K::Call {
                    function,
                    arguments: vec![this],
                },
                self.span(at),
            ),
        });
        Ok(true)
    }

    /// Whether the class `def` has a tag, so that its objects are made
    /// and copied by code.
    pub(crate) fn is_dynamic(&mut self, def: EntityId) -> bool {
        self.p.sema.layout(def).is_some_and(|l| l.dynamic)
    }

    /// The parameters and result a lowered member function `f` has.
    fn signature(&mut self, f: EntityId, at: usize) -> Result<(Vec<Parameter>, ValueType, bool)> {
        let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone() else {
            return Err(LowerError::at(at, "not a function"));
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return Err(LowerError::at(at, "a function without a function type"));
        };
        let ctx = self.p.sema.context_of(f);
        let mut parameters = vec![Parameter::new(THIS, ValueType::Pointer, Span::EMPTY)];
        let mut object = false;
        let return_type = if func.kind == FunctionKind::Destructor {
            ValueType::Unit
        } else {
            let t = self.p.sema.resolve_type(&ft.result, &ctx);
            let c = self.p.sema.canonical(t);
            match self.p.sema.ty(c).clone() {
                Type::LValueReference(_) | Type::RValueReference(_) => ValueType::Pointer,
                _ if self.p.is_void(t) => ValueType::Unit,
                _ if self.p.is_class(t) => {
                    object = true;
                    parameters.push(Parameter::new(RESULT, ValueType::Pointer, Span::EMPTY));
                    ValueType::Unit
                }
                _ => self.scalar_of(t, at)?,
            }
        };
        // Where classes are kept the parameters have the names the
        // function declares, which a method written out is read by:
        // when each has one, no two the same, and none that a name the
        // lowering makes could be.
        let mut names: Vec<&str> = ft
            .parameters
            .iter()
            .filter_map(|p| p.name.as_deref())
            .collect();
        let declared = self.p.typed
            && names.len() == ft.parameters.len()
            && names.iter().all(|n| !n.contains("__"))
            && {
                names.sort_unstable();
                names.windows(2).all(|pair| pair[0] != pair[1])
            };
        for (i, p) in ft.parameters.iter().enumerate() {
            let t = self.p.sema.resolve_type(&p.ty, &ctx);
            let (_, _, vt) = self.parameter_kind(t, at)?;
            let name = match &p.name {
                Some(name) if declared => name.to_string(),
                _ => format!("p{i}"),
            };
            parameters.push(Parameter::new(name, vt, Span::EMPTY));
        }
        Ok((parameters, return_type, object))
    }

    /// What each parameter of the dispatcher of `f`, a member of `class`,
    /// reaches where it is an address, as far as can be stated: the
    /// parameters as [`signature`](Self::signature) gives them.
    fn signature_targets(
        &mut self,
        f: EntityId,
        class: TypeId,
        at: usize,
    ) -> Result<Vec<Option<ValueType>>> {
        let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone() else {
            return Err(LowerError::at(at, "not a function"));
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return Err(LowerError::at(at, "a function without a function type"));
        };
        let ctx = self.p.sema.context_of(f);
        let mut targets = vec![self.p.target(class)];
        if func.kind != FunctionKind::Destructor {
            let t = self.p.sema.resolve_type(&ft.result, &ctx);
            let c = self.p.sema.canonical(t);
            let reference = matches!(
                self.p.sema.ty(c),
                Type::LValueReference(_) | Type::RValueReference(_)
            );
            if !reference && !self.p.is_void(t) && self.p.is_class(t) {
                targets.push(self.p.target(t));
            }
        }
        for p in &ft.parameters {
            let t = self.p.sema.resolve_type(&p.ty, &ctx);
            let (ty, storage, vt) = self.parameter_kind(t, at)?;
            targets.push(match (vt, storage) {
                (ValueType::Pointer, super::Storage::Indirect) => self.p.target(ty),
                (ValueType::Pointer, _) => self.p.pointee(ty),
                _ => None,
            });
        }
        Ok(targets)
    }

    /// The dispatcher of virtual function `f`, a member of class `def`.
    fn dispatcher_function(
        &mut self,
        f: EntityId,
        deleting: bool,
        name_: String,
    ) -> Result<Function> {
        let at = self.p.sema.entity(f).at.unwrap_or(0);
        let def = self
            .p
            .sema
            .entity(f)
            .parent
            .ok_or_else(|| LowerError::at(at, "a virtual function of no class"))?;
        let class = self.p.sema.type_of_entity(def);
        let (parameters, return_type, _) = self.signature(f, at)?;
        if self.p.typed {
            let targets = self.signature_targets(f, class, at)?;
            if targets.len() == parameters.len() {
                self.p.program.claims.targets.insert(name_.clone(), targets);
            }
        }
        let destructor = matches!(
            &self.p.sema.entity(f).kind,
            EntityKind::Function(func) if func.kind == FunctionKind::Destructor
        );
        let mut body = vec![];
        let tag = self.temporary();
        body.push(Statement::Let {
            name: tag.clone(),
            value_type: Some(address_integer()),
            value: Expression::new(
                K::Load {
                    value_type: address_integer(),
                    address: Box::new(name(THIS)),
                    order: Some(ByteOrder::Little),
                },
                Span::EMPTY,
            ),
            span: Span::EMPTY,
        });
        let linkage = self.p.function_linkage(f);
        for (i, t) in self.p.tags.clone().into_iter().enumerate() {
            let (unit, offset) = (t.unit, t.offset);
            let case = if unit == self.p.unit {
                self.tag_case(f, class, &t, destructor, at)?
            } else {
                // A class of another unit: the same function there, if
                // that unit declares it.
                // A function without linkage is of a class only its own
                // unit has, which no other unit's class derives from.
                let Some(spelling) = &linkage else {
                    continue;
                };
                let declared = self.p.declared_in(unit, spelling)?;
                let Some(&g) = declared.first() else {
                    continue;
                };
                self.p.in_unit(unit, |p| {
                    let at = p.sema.entity(g).at.unwrap_or(0);
                    let Some(owner) = p.sema.entity(g).parent else {
                        return Ok(None);
                    };
                    let ctx = p.sema.context_of(g);
                    let mut body = Body::new(p, ctx, None, Returns::Nothing);
                    let class = body.p.sema.type_of_entity(owner);
                    body.tag_case(g, class, &t, destructor, at)
                })?
            };
            let Some((function, target)) = case else {
                continue;
            };
            let delta = i128::from(target) - i128::from(offset);
            let this = if delta == 0 {
                name(THIS)
            } else {
                binary(
                    BinaryOp::Add,
                    name(THIS),
                    constant(delta, offset_integer(), at)?,
                )
            };
            let mut arguments = vec![this];
            arguments.extend(parameters[1..].iter().map(|p| name(&p.name)));
            let call = Expression::new(
                K::Call {
                    function,
                    arguments,
                },
                Span::EMPTY,
            );
            let then_body = if return_type == ValueType::Unit {
                let mut then_body = vec![];
                // A complete object with virtual bases is destroyed as one
                // when its tag is zero.
                if destructor && !t.virtual_bases.is_empty() {
                    let top = if offset == 0 {
                        name(THIS)
                    } else {
                        binary(
                            BinaryOp::Subtract,
                            name(THIS),
                            constant(i128::from(offset), offset_integer(), at)?,
                        )
                    };
                    then_body.push(Statement::Store {
                        address: top,
                        value: constant(0, address_integer(), at)?,
                        order: Some(ByteOrder::Little),
                    });
                }
                then_body.push(Statement::Evaluate { value: call });
                if deleting {
                    let top = if offset == 0 {
                        name(THIS)
                    } else {
                        binary(
                            BinaryOp::Subtract,
                            name(THIS),
                            constant(i128::from(offset), offset_integer(), at)?,
                        )
                    };
                    let free = self.c_library(
                        "free",
                        &[ValueType::Pointer],
                        ValueType::Unit,
                        vec![top],
                        at,
                    );
                    then_body.push(Statement::Evaluate { value: free });
                }
                then_body.push(Statement::Return {
                    value: Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
                });
                then_body
            } else {
                vec![Statement::Return { value: call }]
            };
            body.push(Statement::If {
                condition: binary(
                    BinaryOp::Equal,
                    name(&tag),
                    constant(i as i128 + 1, address_integer(), at)?,
                ),
                then_body,
                else_body: vec![],
            });
        }
        // No class made has an overrider: a pure virtual function called.
        let abort = self.c_library("abort", &[], ValueType::Unit, vec![], at);
        body.push(Statement::Evaluate { value: abort });
        body.push(Statement::Return {
            value: match return_type {
                ValueType::Unit => Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
                vt => Expression::new(K::Zero(vt), Span::EMPTY),
            },
        });
        Ok(Function {
            name: name_,
            parameters,
            return_type,
            body,
            span: Span::EMPTY,
        })
    }

    /// What a dispatcher of virtual function `f`, a member of `class`,
    /// runs for the part at `offset` of a complete `complete`: the
    /// function, and where its object is in the complete one; nothing when
    /// that part is not a `class` or has no overrider.
    fn tag_case(
        &mut self,
        f: EntityId,
        class: TypeId,
        tag: &super::tag::Tag,
        destructor: bool,
        at: usize,
    ) -> Result<Option<(String, u64)>> {
        let (complete, offset) = (tag.complete, tag.offset);
        let (behaving, behaving_offset) = (tag.behaving, tag.behaving_offset);
        let Some(class_def) = self.class_definition(class) else {
            return Ok(None);
        };
        let target = (class_def, offset);
        if destructor {
            if self
                .overriders_of(complete, behaving, behaving_offset, target, f, at)?
                .is_none()
            {
                return Ok(None);
            }
            // Destroyed through a base while a subobject is made or
            // destroyed: not a complete object to destroy.
            if behaving != complete {
                return Ok(None);
            }
            return Ok(Some((self.destructor(complete, at)?, 0)));
        }
        // The part at `offset` is the `class` called on, and which of
        // its instances, when the class is a base more than once.
        let Some((g, target)) =
            self.final_overrider(complete, behaving, behaving_offset, target, f, at)?
        else {
            return Ok(None);
        };
        self.covariant(f, g, at)?;
        let function = match self.p.sema.with_body(g) {
            Some(body_def) => {
                let env = self.p.sema.env_of(body_def);
                self.p.function(body_def, env)?
            }
            // Defined in another unit, or pure: calling it is an error.
            None => match self.p.linked_function(g)? {
                Some(name) => name,
                None => return Ok(None),
            },
        };
        Ok(Some((function, target)))
    }

    /// Checks that overrider `g` of `f` gives what `f` gives: a covariant
    /// result must need no adjustment.
    fn covariant(&mut self, f: EntityId, g: EntityId, at: usize) -> Result<()> {
        let result = |this: &mut Self, h: EntityId| -> Option<TypeId> {
            let EntityKind::Function(func) = this.p.sema.entity(h).kind.clone() else {
                return None;
            };
            let TypeName::Function(ft) = (*func.ty).clone() else {
                return None;
            };
            let ctx = this.p.sema.context_of(h);
            let t = this.p.sema.resolve_type(&ft.result, &ctx);
            Some(this.p.sema.canonical(t))
        };
        let (Some(a), Some(b)) = (result(self, f), result(self, g)) else {
            return Ok(());
        };
        if a == b {
            return Ok(());
        }
        let pointee = |this: &mut Self, t: TypeId| match this.p.sema.ty(t).clone() {
            Type::Pointer(r) | Type::LValueReference(r) | Type::RValueReference(r) => Some(r),
            _ => None,
        };
        if let (Some(base), Some(derived)) = (pointee(self, a), pointee(self, b))
            && self.base_offset(derived, base, at)? == Some(0)
        {
            return Ok(());
        }
        Err(self.unsupported(at, "a covariant result that needs adjusting"))
    }

    /// The dispatchers of every virtual function called, given the
    /// classes made so far.
    pub(crate) fn dispatchers(p: &mut ProgramLowering<'_>) -> Result<Vec<Function>> {
        let mut made = vec![];
        for (unit, f, deleting, name_) in p.dispatchers.clone() {
            let function = p.in_unit(unit, |p| {
                let ctx = p.sema.context_of(f);
                let mut body = Body::new(p, ctx, None, Returns::Nothing);
                body.dispatcher_function(f, deleting, name_)
            })?;
            made.push(function);
        }
        Ok(made)
    }
}
