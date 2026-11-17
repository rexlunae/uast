//! Fields found in their class's layout, bit-fields among them, and the
//! reads and writes of a bit-field: the bytes it spans, read one at a
//! time and put together as a 128-bit integer, so that a read never
//! leaves the object.

use uast_core::Span;
use uast_semantic::{BinaryOp, Expression, ExpressionKind as K, Signedness, Statement, ValueType};

use super::body::Result;
use super::conversions::{binary, constant, name};
use super::field_place::FieldPlace;
use super::{Body, LowerError, Lvalue};
use crate::sema::{EntityId, EntityKind};

const BYTE: ValueType = ValueType::Fixed {
    bits: 8,
    signedness: Signedness::Unsigned,
};
const WIDE: ValueType = ValueType::Fixed {
    bits: 128,
    signedness: Signedness::Unsigned,
};
const WIDE_SIGNED: ValueType = ValueType::Fixed {
    bits: 128,
    signedness: Signedness::Signed,
};

impl Body<'_, '_> {
    /// Where `field` is in class `def`: among its own fields, those of its
    /// anonymous structs and unions, or its bases'.
    pub(crate) fn field_place(
        &mut self,
        def: EntityId,
        field: EntityId,
        at: usize,
    ) -> Result<FieldPlace> {
        let layout = self
            .p
            .sema
            .layout(def)
            .ok_or_else(|| LowerError::at(at, "a class with no layout"))?;
        if let Some(bits) = layout.fields.get(&field).copied() {
            let ty = self.p.sema.declared_type(field);
            let width = match self.p.sema.entity(field).kind.clone() {
                EntityKind::Field(f) => match &f.bit_width {
                    Some(w) => {
                        let ctx = self.p.sema.context_of(field);
                        let n = self
                            .p
                            .sema
                            .evaluate(w.clone(), &ctx)
                            .ok()
                            .and_then(|v| v.integer())
                            .ok_or_else(|| LowerError::at(at, "a bit-field of no width"))?;
                        Some(n as u32)
                    }
                    None => None,
                },
                _ => None,
            };
            return Ok(FieldPlace { bits, ty, width });
        }
        // The members of an anonymous struct or union are the class's.
        for c in self.p.sema.entity(def).children.clone() {
            if !matches!(self.p.sema.entity(c).kind, EntityKind::Field(_))
                || !self.p.sema.entity(c).name.is_empty()
            {
                continue;
            }
            let Some(&outer) = layout.fields.get(&c) else {
                continue;
            };
            let t = self.p.sema.declared_type(c);
            let Some(inner) = self.class_definition(t) else {
                continue;
            };
            if let Ok(p) = self.field_place(inner, field, at) {
                return Ok(FieldPlace {
                    bits: outer + p.bits,
                    ..p
                });
            }
        }
        // Not through a virtual base, which only the object's tag finds.
        for (bdef, offset) in self.nonvirtual_bases(def) {
            if let Ok(p) = self.field_place(bdef, field, at) {
                return Ok(FieldPlace {
                    bits: offset * 8 + p.bits,
                    ..p
                });
            }
        }
        Err(LowerError::at(
            at,
            "a field not found in its class's layout",
        ))
    }

    /// The field `field` of the `def` at `object`: where it is, and its
    /// type.
    pub(crate) fn field_lvalue(
        &mut self,
        def: EntityId,
        field: EntityId,
        object: Expression,
        at: usize,
    ) -> Result<(Lvalue, crate::sema::TypeId)> {
        let p = match self.field_place(def, field, at) {
            Ok(p) => p,
            Err(e) => {
                // A member of a virtual base: found through the tag.
                // The class declaring it, past anonymous unions and
                // structs, whose members are their enclosing class's.
                let derived = self.p.sema.type_of_entity(def);
                let mut owner = self.p.sema.entity(field).parent;
                while let Some(o) = owner
                    && self.p.sema.record(o).is_some()
                    && self.p.sema.entity(o).name.is_empty()
                {
                    owner = self.p.sema.entity(o).parent;
                }
                let Some(owner) = owner else {
                    return Err(e);
                };
                let owner_type = self.p.sema.type_of_entity(owner);
                return match self.base_path(derived, owner_type) {
                    Some(path) if path.virtual_base.is_some() => {
                        let object = self.base_address(object, path, at)?;
                        let odef = self.class_definition(owner_type).unwrap_or(owner);
                        self.field_lvalue(odef, field, object, at)
                    }
                    _ => Err(e),
                };
            }
        };
        let byte = p.bits / 8;
        let address = self.at_offset(object, byte, at)?;
        Ok(match p.width {
            Some(width) => (
                Lvalue::BitField {
                    address,
                    shift: (p.bits % 8) as u32,
                    width,
                },
                p.ty,
            ),
            None if p.bits % 8 != 0 => {
                return Err(self.unsupported(at, "a field not at a byte boundary"));
            }
            None => (Lvalue::Memory(address), p.ty),
        })
    }

    /// How many bytes a bit-field of `width` bits `shift` bits into its
    /// first byte spans.
    fn spanned(shift: u32, width: u32) -> u32 {
        (shift + width).div_ceil(8)
    }

    /// The bit-field's value, a scalar of `vt`.
    pub(crate) fn load_bits(
        &mut self,
        address: &Expression,
        shift: u32,
        width: u32,
        vt: ValueType,
        at: usize,
    ) -> Result<Expression> {
        if width == 0 || width > 64 {
            return Err(self.unsupported(at, "a bit-field of this width"));
        }
        let mut whole: Option<Expression> = None;
        for i in 0..Self::spanned(shift, width) {
            let byte = Expression::new(
                K::Load {
                    value_type: BYTE,
                    address: Box::new(self.at_offset(address.clone(), u64::from(i), at)?),
                    order: None,
                },
                Span::EMPTY,
            );
            let part = binary(
                BinaryOp::ShiftLeft,
                convert(WIDE, byte),
                constant(i128::from(8 * i), WIDE, at)?,
            );
            whole = Some(match whole {
                Some(w) => binary(BinaryOp::BitOr, w, part),
                None => part,
            });
        }
        let whole = whole.expect("a bit-field spans a byte");
        let bits = binary(
            BinaryOp::BitAnd,
            binary(
                BinaryOp::ShiftRight,
                whole,
                constant(i128::from(shift), WIDE, at)?,
            ),
            constant((1i128 << width) - 1, WIDE, at)?,
        );
        Ok(match vt {
            ValueType::Boolean => binary(BinaryOp::NotEqual, bits, constant(0, WIDE, at)?),
            ValueType::Fixed {
                signedness: Signedness::Signed,
                ..
            } => {
                // The field's top bit is its sign.
                let up = i128::from(128 - width);
                let raised = convert(
                    WIDE_SIGNED,
                    binary(BinaryOp::ShiftLeft, bits, constant(up, WIDE, at)?),
                );
                convert(
                    vt,
                    binary(BinaryOp::ShiftRight, raised, constant(up, WIDE_SIGNED, at)?),
                )
            }
            _ => convert(vt, bits),
        })
    }

    /// Writes `value` to the bit-field, leaving the bits around it.
    pub(crate) fn store_bits(
        &mut self,
        address: &Expression,
        shift: u32,
        width: u32,
        value: Expression,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if width == 0 || width > 64 {
            return Err(self.unsupported(at, "a bit-field of this width"));
        }
        let mask = (1u128 << width) - 1;
        let held = self.temporary();
        out.push(Statement::Let {
            name: held.clone(),
            value_type: Some(WIDE),
            value: binary(
                BinaryOp::ShiftLeft,
                binary(
                    BinaryOp::BitAnd,
                    convert(WIDE, value),
                    constant(mask as i128, WIDE, at)?,
                ),
                constant(i128::from(shift), WIDE, at)?,
            ),
            span: self.span(at),
        });
        let field = mask << shift;
        for i in 0..Self::spanned(shift, width) {
            let ours = ((field >> (8 * i)) & 0xff) as i128;
            if ours == 0 {
                continue;
            }
            let place = self.at_offset(address.clone(), u64::from(i), at)?;
            let old = Expression::new(
                K::Load {
                    value_type: BYTE,
                    address: Box::new(place.clone()),
                    order: None,
                },
                Span::EMPTY,
            );
            let kept = binary(BinaryOp::BitAnd, old, constant(!ours & 0xff, BYTE, at)?);
            let new = convert(
                BYTE,
                binary(
                    BinaryOp::BitAnd,
                    binary(
                        BinaryOp::ShiftRight,
                        name(&held),
                        constant(i128::from(8 * i), WIDE, at)?,
                    ),
                    constant(ours, WIDE, at)?,
                ),
            );
            out.push(Statement::Store {
                address: place,
                value: binary(BinaryOp::BitOr, kept, new),
                order: None,
            });
        }
        Ok(())
    }
}

fn convert(to: ValueType, value: Expression) -> Expression {
    Expression::new(
        K::Convert {
            to,
            value: Box::new(value),
        },
        Span::EMPTY,
    )
}

impl Body<'_, '_> {
    /// An operand's value as integral promotion makes it: a bit-field
    /// becomes `int` when `int` holds all its values, else `unsigned
    /// int` when that does, whatever its declared type.
    pub(crate) fn promoted_value(
        &mut self,
        op: super::Operand,
        at: usize,
    ) -> Result<(Expression, crate::sema::TypeId)> {
        let promoted = match &op {
            super::Operand::Object(Lvalue::BitField { width, .. }, t, _) => {
                // Bits past the declared type's are padding: its values
                // are what both hold. A `bool` holds 0 and 1.
                let (bits, signed) = match self.p.scalar(*t) {
                    Some(ValueType::Fixed { bits, signedness }) => {
                        (u64::from(bits), signedness == Signedness::Signed)
                    }
                    _ => (1, false),
                };
                let bare = self.bare(*t);
                let bits = if matches!(
                    self.p.sema.ty(bare),
                    crate::sema::Type::Builtin(crate::sema::Builtin::Bool)
                ) {
                    1
                } else {
                    bits
                };
                let width = u64::from(*width).min(bits);
                let mut int = |b| self.p.sema.intern(crate::sema::Type::Builtin(b));
                if width < 32 || (signed && width == 32) {
                    Some(int(crate::sema::Builtin::Int))
                } else if width == 32 {
                    Some(int(crate::sema::Builtin::UnsignedInt))
                } else {
                    None
                }
            }
            _ => None,
        };
        let (e, t) = self.value(op, at)?;
        match promoted {
            Some(p)
                if !matches!(
                    self.p.scalar(t),
                    Some(ValueType::Float | ValueType::Float32)
                ) =>
            {
                Ok((self.convert(e, t, p, at)?, p))
            }
            _ => Ok((e, t)),
        }
    }
}
