//! A braced list passed as an argument: the object it initializes, made
//! once the parameter it is passed to is known.

use uast_semantic::{Statement, ValueType};

use super::body::Result;
use super::conversions::constant;
use super::list_items::ListItems;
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
            // A class taken by value from a list of its own type is made
            // by an initializer-list constructor when it has one, as
            // overload resolution ranked it.
            let by_list_constructor = class
                && !matches!(
                    self.p.sema.ty(c),
                    Type::LValueReference(_) | Type::RValueReference(_)
                )
                && self.class_definition(t).is_some_and(|def| {
                    self.p
                        .sema
                        .declared_constructors(def)
                        .into_iter()
                        .any(|k| self.p.sema.is_initializer_list_constructor(k))
                });
            if !class || self.bare(from) == t && !by_list_constructor {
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
                    let widths = self.expanded_widths(&items)?;
                    let size = self
                        .p
                        .sema
                        .elided_count(element, &items, &widths)
                        .ok_or_else(|| {
                            LowerError::at(at, "more initializers than the array has elements")
                        })?;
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
        let list = self.temporary_object(t, Init::Default, at, out)?;
        let Operand::Object(place, _, _) = &list else {
            unreachable!("a temporary is an object");
        };
        let object = self.address(place);
        self.fill_initializer_list(items, t, element, object, at, out)?;
        Ok(list)
    }

    /// A named `std::initializer_list<element>` of class type `t` at
    /// `target`, initialized from the braced list `items`: its array
    /// lives as long as the variable does, which a frame temporary of
    /// elements that nothing destroys does for a local. A list of
    /// elements that are destroyed, or one of static duration, is
    /// refused.
    pub(crate) fn named_initializer_list(
        &mut self,
        items: Vec<Tokens>,
        t: TypeId,
        element: TypeId,
        target: &super::Lvalue,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if self.needs_cleanup(element) {
            return Err(self.unsupported(
                at,
                "a named `initializer_list` of elements that are destroyed",
            ));
        }
        // A global or static list outlives the frame that makes its
        // array.
        if let super::Lvalue::Memory(address) = target
            && let uast_semantic::ExpressionKind::Address(place) = &address.kind
            && place.path.is_empty()
            && self.p.program.globals.iter().any(|g| g.name == place.root)
        {
            return Err(self.unsupported(at, "a global or static `initializer_list`"));
        }
        let object = self.address(target);
        self.fill_initializer_list(items, t, element, object, at, out)
    }

    /// Fills the `std::initializer_list` at `object` with a temporary
    /// array the list `items` initializes.
    fn fill_initializer_list(
        &mut self,
        items: Vec<Tokens>,
        t: TypeId,
        element: TypeId,
        object: uast_semantic::Expression,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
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
        let (begin_place, _) = self.field_lvalue(def, *first, object.clone(), at)?;
        self.store(&begin_place, pointer_t, begin, at, out)?;
        let (size_place, size_t) = self.field_lvalue(def, *second, object, at)?;
        let vt = self.scalar_of(size_t, at)?;
        let size = constant(n as i128, vt, at)?;
        self.store(&size_place, size_t, size, at, out)?;
        Ok(())
    }
}

impl Body<'_, '_> {
    /// The items of the braced list `items`, to read one at a time with
    /// `next_item`.
    pub(crate) fn list_items(&mut self, items: &[Tokens]) -> Result<ListItems> {
        let left = self.expanded_length(items)?;
        Ok(ListItems {
            items: items.to_vec(),
            next: 0,
            expanding: None,
            left,
        })
    }

    /// How the next item of `list` initializes the element or member it
    /// is for. A pack expansion's element is lowered here, when it is
    /// read, so that each item runs after the element before it is
    /// initialized and before the one after it, and keeps its category.
    pub(crate) fn next_item(
        &mut self,
        list: &mut ListItems,
        out: &mut Vec<Statement>,
    ) -> Result<Option<Init>> {
        loop {
            if let Some((pattern, expansion, k)) = &mut list.expanding {
                if *k < expansion.length {
                    let (pattern, expansion, index) = (pattern.clone(), &*expansion, *k);
                    *k += 1;
                    list.left -= 1;
                    let op = self.element_operand(pattern.clone(), index, expansion, out)?;
                    return Ok(Some(Init::Operand(op, pattern.start)));
                }
                list.expanding = None;
            }
            let Some(r) = list.items.get(list.next).cloned() else {
                return Ok(None);
            };
            list.next += 1;
            if self.text(r.start) == "{" {
                list.left -= 1;
                let close = self.matching(r.start)?;
                return Ok(Some(Init::Braced(self.items(r.start + 1, close))));
            }
            if self.is_expansion(&r) {
                let pattern = r.start..r.end - 1;
                let expansion = self.expansion(pattern.clone())?;
                list.expanding = Some((pattern, expansion, 0));
                continue;
            }
            list.left -= 1;
            return Ok(Some(Init::Expression(r)));
        }
    }

    /// How many items a braced list has, a pack expansion's elements
    /// counted.
    pub(crate) fn expanded_length(&mut self, items: &[Tokens]) -> Result<u64> {
        Ok(self.expanded_widths(items)?.iter().sum())
    }

    /// How many items each of a braced list's items stands for: a pack
    /// expansion its elements, the rest one.
    pub(crate) fn expanded_widths(&mut self, items: &[Tokens]) -> Result<Vec<u64>> {
        let mut widths = Vec::with_capacity(items.len());
        for r in items {
            widths.push(if self.text(r.start) != "{" && self.is_expansion(r) {
                self.expansion(r.start..r.end - 1)?.length as u64
            } else {
                1
            });
        }
        Ok(widths)
    }
}
