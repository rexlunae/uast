//! A braced list passed as an argument: the object it initializes, made
//! once the parameter it is passed to is known.

use uast_semantic::{Statement, ValueType};

use super::body::Result;
use super::conversions::constant;
use super::{Body, Init, LowerError, Operand};
use crate::sema::{Category, EntityKind, Type, TypeId};
use crate::syntax::Tokens;

impl Body<'_, '_> {
    /// The object the braced list `items` initializes for a parameter of
    /// type `pt`: a temporary array or class object, an
    /// `std::initializer_list` over a temporary array, or a scalar.
    pub(crate) fn list_argument(
        &mut self,
        items: Vec<Tokens>,
        pt: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let c = self.p.sema.canonical(pt);
        let target = match *self.p.sema.ty(c) {
            Type::LValueReference(r) | Type::RValueReference(r) => r,
            _ => pt,
        };
        let t = self.bare(target);
        let tc = self.p.sema.canonical(t);
        if let Some(element) = self.p.sema.initializer_list_element(tc) {
            return self.initializer_list(items, t, element, at, out);
        }
        let array = matches!(
            self.p.sema.ty(tc),
            Type::ConstantArray { .. } | Type::IncompleteArray(_)
        );
        let class = self.p.is_class(t);
        // One item of a type that is not a class or an aggregate, or of
        // the class itself: the item, which a reference binds when it
        // can, as overload resolution ranked it.
        if let [one] = items.as_slice()
            && self.text(one.start) != "{"
            && !self.is_expansion(one)
            && !array
        {
            let unevaluated = self.unevaluated(one.clone())?;
            let (from, _) = self.typed(&unevaluated, one.start)?;
            if !class || self.bare(from) == t {
                let op = self.operand_in(one.clone(), out)?;
                let (_, category) = self.typed(&op, one.start)?;
                let binds = match *self.p.sema.ty(c) {
                    Type::LValueReference(_) => true,
                    Type::RValueReference(_) => category != Category::LValue,
                    _ => true,
                };
                if binds {
                    return Ok(op);
                }
                // An rvalue reference to a copy of an lvalue.
                if class {
                    return self.temporary_object(t, Init::Operand(op, one.start), at, out);
                }
                let v = self.value_as(op, t, one.start, out)?;
                return Ok(Operand::Value(v, t));
            }
        }
        if array || class {
            let t = match self.p.sema.ty(tc).clone() {
                // `T[]` takes the list's length.
                Type::IncompleteArray(element) => {
                    let size = self.expanded_length(&items)?;
                    self.p.sema.intern(Type::ConstantArray { element, size })
                }
                _ => t,
            };
            return self.temporary_object(t, Init::Braced(items), at, out);
        }
        match items.as_slice() {
            [] => {
                let vt = self.scalar_of(t, at)?;
                Ok(Operand::Value(constant(0, vt, at)?, t))
            }
            _ => Err(LowerError::at(
                at,
                "a scalar initialized from a list of other than one item",
            )),
        }
    }

    /// `std::initializer_list<element>`, of class type `t`, over a
    /// temporary array the list `items` initializes: its first field
    /// points at the array's first element and its second is the
    /// array's length, as libc++ lays it out.
    fn initializer_list(
        &mut self,
        items: Vec<Tokens>,
        t: TypeId,
        element: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let n = self.expanded_length(&items)? as usize;
        let pointer_t = {
            let e = self.p.sema.qualify(element, true, false);
            self.p.sema.intern(Type::Pointer(e))
        };
        let begin = if n == 0 {
            constant(0, ValueType::Pointer, at)?
        } else {
            let array_t = self.p.sema.intern(Type::ConstantArray {
                element,
                size: n as u64,
            });
            let Operand::Object(place, _, _) =
                self.temporary_object(array_t, Init::Braced(items), at, out)?
            else {
                unreachable!("a temporary is an object");
            };
            self.address(&place)
        };
        let def = self
            .class_definition(t)
            .ok_or_else(|| LowerError::at(at, "an `initializer_list` that is not defined"))?;
        let fields: Vec<_> = self
            .p
            .sema
            .entity(def)
            .children
            .clone()
            .into_iter()
            .filter(|c| matches!(self.p.sema.entity(*c).kind, EntityKind::Field(_)))
            .collect();
        let [first, second] = fields.as_slice() else {
            return Err(self.unsupported(at, "an `initializer_list` not laid out as libc++'s"));
        };
        let list = self.temporary_object(t, Init::Default, at, out)?;
        let Operand::Object(place, _, _) = &list else {
            unreachable!("a temporary is an object");
        };
        let object = self.address(place);
        let (begin_place, _) = self.field_lvalue(def, *first, object.clone(), at)?;
        self.store(&begin_place, pointer_t, begin, at, out)?;
        let (size_place, size_t) = self.field_lvalue(def, *second, object, at)?;
        let vt = self.scalar_of(size_t, at)?;
        let size = constant(n as i128, vt, at)?;
        self.store(&size_place, size_t, size, at, out)?;
        Ok(list)
    }
}

impl Body<'_, '_> {
    /// How each item of a braced list initializes the element or member
    /// it is for, a pack expansion's elements each an item of their own.
    pub(crate) fn expanded_items(
        &mut self,
        items: &[Tokens],
        out: &mut Vec<Statement>,
    ) -> Result<Vec<Init>> {
        // With an expansion, which is lowered here, the other items are
        // lowered here too, so that all run in order.
        let eager = items
            .iter()
            .any(|r| self.text(r.start) != "{" && self.is_expansion(r));
        let mut inits = vec![];
        for r in items {
            if self.text(r.start) == "{" {
                let close = self.matching(r.start)?;
                inits.push(Init::Braced(self.items(r.start + 1, close)));
            } else if eager && !self.is_expansion(r) {
                let op = self.operand_in(r.clone(), out)?;
                let op = self.read_now(op, r.start, out)?;
                inits.push(Init::Operand(op, r.start));
            } else if self.is_expansion(r) {
                let pattern = r.start..r.end - 1;
                let expansion = self.expansion(pattern.clone())?;
                for k in 0..expansion.length {
                    let op = self.element_operand(pattern.clone(), k, &expansion, out)?;
                    let op = self.read_now(op, r.start, out)?;
                    inits.push(Init::Operand(op, r.start));
                }
            } else {
                inits.push(Init::Expression(r.clone()));
            }
        }
        Ok(inits)
    }

    /// A scalar object's value read now, before the items after it run;
    /// another operand as it is.
    fn read_now(&mut self, op: Operand, at: usize, out: &mut Vec<Statement>) -> Result<Operand> {
        let Operand::Object(_, t, _) = &op else {
            return Ok(op);
        };
        let Some(vt) = self.p.scalar(*t) else {
            return Ok(op);
        };
        let (e, t) = self.value(op, at)?;
        let e = self.kept(e, vt, out);
        Ok(Operand::Value(e, t))
    }

    /// How many items a braced list has, a pack expansion's elements
    /// counted.
    pub(crate) fn expanded_length(&mut self, items: &[Tokens]) -> Result<u64> {
        let mut n = 0;
        for r in items {
            n += if self.text(r.start) != "{" && self.is_expansion(r) {
                self.expansion(r.start..r.end - 1)?.length as u64
            } else {
                1
            };
        }
        Ok(n)
    }
}
