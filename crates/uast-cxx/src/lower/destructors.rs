//! Objects destroyed: locals when their scope ends or a jump leaves it,
//! temporaries when their full-expression ends, members and bases when
//! the object holding them is destroyed.

use uast_core::Span;
use uast_semantic::{BinaryOp, Expression, ExpressionKind as K, Statement};

use super::body::{Result, THIS};
use super::conversions::{binary, constant, name, offset_integer};
use super::{Body, Cleanup, DeferredReturn, LowerError, OrderFrame, OrderSide, PendingKind, Scope};
use crate::sema::{EntityId, EntityKind, FunctionKind, Type, TypeId};

impl Body<'_, '_> {
    /// Whether objects of type `t` (a class or an array of them) must be
    /// destroyed by code.
    pub(crate) fn needs_cleanup(&mut self, t: TypeId) -> bool {
        let c = self.p.sema.canonical(t);
        if matches!(
            self.p.sema.ty(c),
            Type::LValueReference(_) | Type::RValueReference(_)
        ) {
            // A reference names an object something else owns.
            return false;
        }
        self.element_class(t)
            .is_some_and(|def| self.needs_destruction(def))
    }

    /// The function destroying objects of the class `def` defines.
    pub(crate) fn destructor(&mut self, def: EntityId, _at: usize) -> Result<String> {
        let children = self.p.sema.entity(def).children.clone();
        for c in children {
            let EntityKind::Function(f) = self.p.sema.entity(c).kind.clone() else {
                continue;
            };
            if f.kind == FunctionKind::Destructor
                && let Some(body) = self.p.sema.with_body(c)
            {
                let env = self.p.sema.env_of(body);
                return self.p.function(body, env);
            }
            // Declared here, defined in another unit.
            if f.kind == FunctionKind::Destructor
                && f.definition == crate::syntax::Definition::None
                && let Some(name) = self.p.linked_function(c)?
            {
                return Ok(name);
            }
        }
        Ok(self.p.implicit(def, PendingKind::DefaultDestructor))
    }

    /// Destroys the object of type `t` at `address`, when it must be.
    pub(crate) fn destroy(
        &mut self,
        address: Expression,
        t: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if !self.needs_cleanup(t) {
            return Ok(());
        }
        let b = self.bare(t);
        if let Type::ConstantArray { element, size } = self.p.sema.ty(b).clone() {
            // The elements, last first.
            let element_size = self.p.size_of(element, at)?;
            for i in (0..size).rev() {
                let place = if i == 0 {
                    address.clone()
                } else {
                    binary(
                        BinaryOp::Add,
                        address.clone(),
                        constant((i * element_size) as i128, offset_integer(), at)?,
                    )
                };
                self.destroy(place, element, at, out)?;
            }
            return Ok(());
        }
        let def = self
            .class_definition(b)
            .ok_or_else(|| LowerError::at(at, "destroying an object of no class"))?;
        let function = self.destructor(def, at)?;
        // Its destructor learns from a zero tag that it destroys a
        // complete object.
        let address = if self.has_virtual_bases(def) {
            let address = self.kept(address, uast_semantic::ValueType::Pointer, out);
            let zero = constant(0, super::conversions::address_integer(), at)?;
            let store = self.store_tag(address.clone(), zero);
            out.push(store);
            address
        } else {
            address
        };
        out.push(Statement::Evaluate {
            value: Expression::new(
                K::Call {
                    function,
                    arguments: vec![address],
                },
                self.span(at),
            ),
        });
        Ok(())
    }

    /// Destroys the members and then the bases of the object `this`
    /// points to, a `def`, each in reverse order.
    pub(crate) fn destroy_members(
        &mut self,
        def: EntityId,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let at = self.p.sema.entity(def).at.unwrap_or(0);
        let children = self.p.sema.entity(def).children.clone();
        for c in children.into_iter().rev() {
            let EntityKind::Field(f) = &self.p.sema.entity(c).kind else {
                continue;
            };
            // An unnamed bit-field is padding, which nothing destroys.
            if f.bit_width.is_some() {
                continue;
            }
            let p = self.field_place(def, c, at)?;
            if p.width.is_none() && self.needs_cleanup(p.ty) {
                let (offset, ty) = (p.bits / 8, p.ty);
                let address = self.at_offset(name(THIS), offset, at)?;
                self.destroy(address, ty, at, out)?;
            }
        }
        let layout = self
            .p
            .sema
            .layout(def)
            .ok_or_else(|| LowerError::at(at, "a class with no layout"))?;
        let bases = self.p.sema.bases(def).iter().copied().collect::<Vec<_>>();
        let flags = self.p.sema.virtual_flags(def);
        // A base stated as an interface has a destructor that does
        // nothing but write its tag, in an object nothing reads again.
        let implements = self.p.implements(def);
        for (i, b) in bases.into_iter().enumerate().rev() {
            if implements || !self.needs_cleanup(b) || flags.get(i).copied().unwrap_or(false) {
                continue;
            }
            let bdef = self
                .class_definition(b)
                .ok_or_else(|| LowerError::at(at, "a base that is not defined"))?;
            let offset = layout
                .bases
                .iter()
                .find(|(d, _)| *d == bdef)
                .map(|(_, o)| *o)
                .unwrap_or(0);
            let address = self.at_offset(name(THIS), offset, at)?;
            self.destroy_subobject(def, bdef, address, at, out)?;
        }
        // A complete object's virtual bases last, each once.
        if !layout.virtual_bases.is_empty() {
            let mut destroyed = vec![];
            for v in self.virtual_base_order(def).into_iter().rev() {
                let vt = self.p.sema.type_of_entity(v);
                if !self.needs_cleanup(vt) {
                    continue;
                }
                let offset = self.virtual_base_offset(def, v, at)?;
                let address = self.at_offset(name(THIS), offset, at)?;
                self.destroy_subobject(def, v, address, at, &mut destroyed)?;
            }
            let complete = self.as_complete_object(at)?;
            out.push(Statement::If {
                condition: complete,
                then_body: destroyed,
                else_body: vec![],
            });
        }
        Ok(())
    }

    /// Destroys the subobject of class `x` at `address` of the object a
    /// destructor of `def` runs on: one with virtual bases of its own
    /// told which subobject it is.
    fn destroy_subobject(
        &mut self,
        def: EntityId,
        x: EntityId,
        address: Expression,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if !self.has_virtual_bases(x) {
            let t = self.p.sema.type_of_entity(x);
            return self.destroy(address, t, at, out);
        }
        let tag = self.subobject_tag(def, x, at)?;
        let store = self.store_tag(address.clone(), tag);
        out.push(store);
        let function = self.destructor(x, at)?;
        out.push(Statement::Evaluate {
            value: Expression::new(
                K::Call {
                    function,
                    arguments: vec![address],
                },
                self.span(at),
            ),
        });
        Ok(())
    }

    /// The address `offset` bytes past `address`.
    pub(crate) fn at_offset(
        &self,
        address: Expression,
        offset: u64,
        at: usize,
    ) -> Result<Expression> {
        Ok(if offset == 0 {
            address
        } else {
            binary(
                BinaryOp::Add,
                address,
                constant(offset as i128, offset_integer(), at)?,
            )
        })
    }

    pub(crate) fn open_scope(&mut self) {
        let saved = self.ctx.scope;
        self.ctx.scope = self
            .p
            .sema
            .block_scope(saved, self.pos, self.ctx.env.as_deref());
        self.scopes.push(Scope {
            names: Some(saved),
            ..Scope::default()
        });
    }

    /// Ends the innermost scope, destroying what it holds.
    pub(crate) fn close_scope(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let scope = self.scopes.pop().expect("a scope is open");
        if let Some(names) = scope.names {
            self.ctx.scope = names;
        }
        for c in scope.cleanups.into_iter().rev() {
            self.destroy_cleanup(c, out)?;
        }
        Ok(())
    }

    /// Destroys what the scopes from `depth` in hold, innermost first,
    /// for a jump out of them; the scopes stay open.
    pub(crate) fn leave_scopes(&mut self, depth: usize, out: &mut Vec<Statement>) -> Result<()> {
        let cleanups: Vec<Cleanup> = self.scopes[depth.min(self.scopes.len())..]
            .iter()
            .rev()
            .flat_map(|s| s.cleanups.iter().rev().cloned())
            .collect();
        for c in cleanups {
            self.destroy_cleanup(c, out)?;
        }
        Ok(())
    }

    /// The construction order for the next cleanup made.
    fn next_cleanup_order(&mut self) -> usize {
        let order = self.cleanup_count;
        self.cleanup_count += 1;
        order
    }

    /// Notes a temporary of type `t` at `address`, destroyed when its
    /// full-expression ends.
    pub(crate) fn temporary_made(&mut self, address: Expression, t: TypeId) {
        if self.needs_cleanup(t) {
            let order = self.next_cleanup_order();
            self.temporaries.push(Cleanup {
                address,
                ty: t,
                guard: None,
                order,
            });
        }
    }

    /// Notes a local object of type `t` at `address`, destroyed when its
    /// scope ends.
    pub(crate) fn local_made(&mut self, address: Expression, t: TypeId) {
        if self.needs_cleanup(t) {
            let order = self.next_cleanup_order();
            self.scopes
                .last_mut()
                .expect("a scope is open")
                .cleanups
                .push(Cleanup {
                    address,
                    ty: t,
                    guard: None,
                    order,
                });
        }
    }

    /// Every temporary and open scope's locals pending now, in the order
    /// they were made.
    fn live_cleanups(&self) -> Vec<Cleanup> {
        let mut cleanups: Vec<Cleanup> = self.temporaries.clone();
        for scope in &self.scopes {
            cleanups.extend(scope.cleanups.iter().cloned());
        }
        cleanups.sort_by_key(|c| c.order);
        cleanups
    }

    /// Destroys every pending temporary and local on a path that leaves
    /// them, a `return`, in the reverse of the order they were made,
    /// while they stay pending for the path that goes on.
    pub(crate) fn leave_cleanups(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let pending = self.live_cleanups();
        for c in pending.into_iter().rev() {
            self.destroy_cleanup(c, out)?;
        }
        Ok(())
    }

    /// Ends a full-expression: the temporaries made since `mark` are
    /// destroyed, the last made first.
    pub(crate) fn end_temporaries(&mut self, mark: usize, out: &mut Vec<Statement>) -> Result<()> {
        let made: Vec<Cleanup> = self.temporaries.drain(mark..).collect();
        for c in made.into_iter().rev() {
            self.destroy_cleanup(c, out)?;
        }
        Ok(())
    }

    /// Starts reading an assignment's operands, whose built-in path may
    /// run the right one before the left.
    pub(crate) fn begin_order_frame(&mut self) -> usize {
        let barrier = self.temporaries.len();
        let start_order = self.cleanup_count;
        let frame = self.order_frames.len();
        self.order_frames.push(OrderFrame {
            barrier,
            left_len: 0,
            side: OrderSide::Left,
            start_order,
            left_end_order: start_order,
        });
        self.order_active.push(frame);
        frame
    }

    /// The left operand is read: the next one is the right, and a return
    /// in either remembers which side of the frame it was in.
    pub(crate) fn finish_order_left(&mut self, frame: usize) {
        let left_len = self.temporaries.len() - self.order_frames[frame].barrier;
        let left_end_order = self.cleanup_count;
        let order = &mut self.order_frames[frame];
        order.left_len = left_len;
        order.side = OrderSide::Right;
        order.left_end_order = left_end_order;
    }

    /// The assignment's operands are read: its frame is no longer active.
    pub(crate) fn pop_order_frame(&mut self, frame: usize) {
        debug_assert_eq!(self.order_active.last().copied(), Some(frame));
        self.order_active.pop();
    }

    /// The frame's cleanups are in their execution order: the right
    /// operand's, when `right` is given, come before the left's, so a
    /// return on either side destroys those that were made before it.
    pub(crate) fn apply_order_frame(&mut self, frame: usize, right: Option<Vec<Cleanup>>) {
        let start = self.order_frames[frame].start_order;
        let left_end = self.order_frames[frame].left_end_order;
        for site in self.deferred_returns.values_mut() {
            let Some(i) = site.frames.iter().position(|(f, _)| *f == frame) else {
                continue;
            };
            let (_, side) = site.frames.remove(i);
            let Some(right) = &right else {
                continue;
            };
            match side {
                OrderSide::Left => {
                    let at = site
                        .pending
                        .iter()
                        .position(|c| c.order >= start)
                        .unwrap_or(site.pending.len());
                    site.pending.splice(at..at, right.iter().cloned());
                }
                OrderSide::Right => {
                    site.pending
                        .retain(|c| !(start..left_end).contains(&c.order));
                }
            }
        }
    }

    /// Ends an assignment frame whose operands keep their lowering order.
    pub(crate) fn finish_order_frame(&mut self, frame: usize) {
        self.pop_order_frame(frame);
        self.apply_order_frame(frame, None);
    }

    /// A scalar built-in assignment runs its right operand before its
    /// left: renumber the cleanups both made so their construction order
    /// is the order they actually ran in.
    pub(crate) fn apply_scalar_order_frame(&mut self, frame: usize) {
        let start = self.order_frames[frame].start_order;
        let left_end = self.order_frames[frame].left_end_order;
        let end = self.cleanup_count;
        let remap = move |order: usize| {
            if (left_end..end).contains(&order) {
                start + (order - left_end)
            } else if (start..left_end).contains(&order) {
                order + (end - left_end)
            } else {
                order
            }
        };
        for cleanup in &mut self.temporaries {
            cleanup.order = remap(cleanup.order);
        }
        for scope in &mut self.scopes {
            for cleanup in &mut scope.cleanups {
                cleanup.order = remap(cleanup.order);
            }
        }
        for site in self.deferred_returns.values_mut() {
            for cleanup in &mut site.pending {
                cleanup.order = remap(cleanup.order);
            }
        }
    }

    /// A return whose enclosing cleanups' ordering waits for the active
    /// assignments to know their execution order.
    pub(crate) fn defer_leave_cleanups(&mut self, out: &mut Vec<Statement>) {
        let id = self.deferred_count;
        self.deferred_count += 1;
        let marker = format!("\u{1}deferred-return-{id}");
        let pending = self.live_cleanups();
        let frames = self
            .order_active
            .iter()
            .map(|frame| (*frame, self.order_frames[*frame].side))
            .collect();
        let site = DeferredReturn { pending, frames };
        self.deferred_returns.insert(marker.clone(), site);
        out.push(Statement::Label { name: marker });
    }

    /// Destroys the temporaries of every deferred return in `statements`,
    /// replacing its marker label.
    pub(crate) fn resolve_deferred_in(&mut self, statements: &mut Vec<Statement>) -> Result<()> {
        let mut i = 0;
        while i < statements.len() {
            let marker = match &statements[i] {
                Statement::Label { name } if self.deferred_returns.contains_key(name) => {
                    Some(name.clone())
                }
                _ => None,
            };
            if let Some(marker) = marker {
                let site = self
                    .deferred_returns
                    .remove(&marker)
                    .expect("a deferred return");
                let mut replacement = vec![];
                for c in site.pending.into_iter().rev() {
                    self.destroy_cleanup(c, &mut replacement)?;
                }
                statements.splice(i..=i, replacement);
                continue;
            }
            match &mut statements[i] {
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    self.resolve_deferred_in(then_body)?;
                    self.resolve_deferred_in(else_body)?;
                }
                Statement::While { body, .. } => self.resolve_deferred_in(body)?,
                Statement::ForEach { body, .. } => self.resolve_deferred_in(body)?,
                _ => {}
            }
            i += 1;
        }
        Ok(())
    }

    /// Destroys the object `c` notes: if it was made in one branch of
    /// `?:`, only when that branch ran.
    fn destroy_cleanup(&mut self, c: Cleanup, out: &mut Vec<Statement>) -> Result<()> {
        let Some(guard) = c.guard else {
            return self.destroy(c.address, c.ty, 0, out);
        };
        let mut then_body = vec![];
        self.destroy(c.address, c.ty, 0, &mut then_body)?;
        out.push(Statement::If {
            condition: guard,
            then_body,
            else_body: vec![],
        });
        Ok(())
    }

    /// A temporary bound to a reference lives as long as the reference:
    /// the one at `address`, if one is, moves to the innermost scope.
    pub(crate) fn extend_temporary(&mut self, address: &Expression, mark: usize) {
        if let Some(i) = self.temporaries[mark..]
            .iter()
            .position(|c| c.address == *address)
        {
            let c = self.temporaries.remove(mark + i);
            self.scopes
                .last_mut()
                .expect("a scope is open")
                .cleanups
                .push(c);
        }
    }

    /// A value kept in a binding when temporaries are about to be
    /// destroyed after it is computed, so it is computed before.
    pub(crate) fn kept(
        &mut self,
        e: Expression,
        vt: uast_semantic::ValueType,
        out: &mut Vec<Statement>,
    ) -> Expression {
        if matches!(e.kind, K::Literal(_) | K::Zero(_)) {
            return e;
        }
        let t = self.temporary();
        out.push(Statement::Let {
            name: t.clone(),
            value_type: Some(vt),
            value: e,
            span: Span::EMPTY,
        });
        name(&t)
    }
}
