//! Values read from objects, written to them, and converted between
//! scalar types as C++ converts them.

use uast_core::{ByteOrder, Span};
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Literal, Place, Signedness, Statement, ValueType,
};

use super::body::Result;
use super::{Body, LowerError, Lvalue, Operand};
use crate::sema::{Builtin, Type, TypeId};

/// A constant of a scalar value type.
pub(crate) fn constant(i: i128, vt: ValueType, at: usize) -> Result<Expression> {
    let kind = match vt {
        ValueType::Fixed { bits, signedness } => K::Literal(Literal::Fixed {
            value: wrap(i, bits, signedness).to_string(),
            bits,
            signedness,
        }),
        ValueType::Boolean => K::Literal(Literal::Boolean(i != 0)),
        ValueType::Pointer => K::Convert {
            to: ValueType::Pointer,
            value: Box::new(constant(i, address_integer(), at)?),
        },
        // An integer's value as a floating type holds it, rounded to
        // the nearest: `const float k = 1000000;`.
        ValueType::Float => K::Literal(Literal::Float(format!("{:?}", i as f64))),
        ValueType::Float32 => K::Convert {
            to: ValueType::Float32,
            value: Box::new(Expression::new(
                K::Literal(Literal::Float(format!("{:?}", f64::from(i as f32)))),
                Span::EMPTY,
            )),
        },
        _ => return Err(LowerError::at(at, format!("a constant of {vt:?}"))),
    };
    Ok(Expression::new(kind, Span::EMPTY))
}

/// The integer type an address converts to and from.
/// What a `bool` is in memory: a byte.
pub(crate) const BOOL_BYTE: ValueType = ValueType::Fixed {
    bits: 8,
    signedness: Signedness::Unsigned,
};

pub(crate) fn address_integer() -> ValueType {
    ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    }
}

/// The signed integer type a difference of addresses is.
pub(crate) fn offset_integer() -> ValueType {
    ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Signed,
    }
}

/// `value` kept to `bits` bits, as a number of that signedness.
fn wrap(value: i128, bits: u16, signedness: Signedness) -> i128 {
    if bits >= 128 {
        return value;
    }
    let mask = (1i128 << bits) - 1;
    let v = value & mask;
    if signedness == Signedness::Signed && v >> (bits - 1) & 1 == 1 {
        v - (1i128 << bits)
    } else {
        v
    }
}

pub(crate) fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    Expression::new(
        K::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        Span::EMPTY,
    )
}

pub(crate) fn name(binding: &str) -> Expression {
    Expression::new(K::Name(binding.into()), Span::EMPTY)
}

/// The address of the object a binding holds.
pub(crate) fn address_of_binding(binding: &str) -> Expression {
    Expression::new(
        K::Address(Place {
            root: binding.into(),
            path: vec![],
        }),
        Span::EMPTY,
    )
}

/// The byte order a load or store of `vt` states.
pub(crate) fn order(vt: ValueType) -> Option<ByteOrder> {
    match vt {
        ValueType::Boolean => None,
        ValueType::Fixed { bits: 8, .. } => None,
        _ => Some(ByteOrder::Little),
    }
}

impl Body<'_, '_> {
    pub(crate) fn builtin(&mut self, b: Builtin) -> TypeId {
        self.p.sema.intern(Type::Builtin(b))
    }

    /// A type without references, `const` or `volatile`, canonical.
    pub(crate) fn bare(&mut self, t: TypeId) -> TypeId {
        let c = self.p.sema.canonical(t);
        let c = self.p.sema.remove_reference(c);
        let c = self.p.sema.canonical(c);
        self.p.sema.unqualified(c)
    }

    /// The scalar value type of `t`, or an error at `at`.
    pub(crate) fn scalar_of(&mut self, t: TypeId, at: usize) -> Result<ValueType> {
        match self.p.scalar(t) {
            Some(vt) => Ok(vt),
            None => {
                let spelled = self.p.sema.spelling(t);
                Err(LowerError::at(
                    at,
                    format!("a value of type `{spelled}`, which has no lowering yet"),
                ))
            }
        }
    }

    /// The scalar an object of type `t` holds, read.
    pub(crate) fn load(&mut self, place: &Lvalue, t: TypeId, at: usize) -> Result<Expression> {
        let vt = self.scalar_of(t, at)?;
        if let Lvalue::BitField {
            address,
            shift,
            width,
        } = place
        {
            return self.load_bits(address, *shift, *width, vt, at);
        }
        // A `bool` in memory is a byte, 0 or 1.
        if vt == ValueType::Boolean
            && let Lvalue::Memory(address) = place
        {
            let byte = Expression::new(
                K::Load {
                    value_type: BOOL_BYTE,
                    address: Box::new(address.clone()),
                    order: None,
                },
                self.span(at),
            );
            return Ok(binary(
                BinaryOp::NotEqual,
                byte,
                constant(0, BOOL_BYTE, at)?,
            ));
        }
        Ok(match place {
            Lvalue::Binding(b) => name(b),
            Lvalue::BitField { .. } => unreachable!("read above"),
            Lvalue::Memory(address) => Expression::new(
                K::Load {
                    value_type: vt,
                    address: Box::new(address.clone()),
                    order: order(vt),
                },
                self.span(at),
            ),
        })
    }

    /// Writes `value`, a scalar of type `t`, to an object.
    pub(crate) fn store(
        &mut self,
        place: &Lvalue,
        t: TypeId,
        value: Expression,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let vt = self.scalar_of(t, at)?;
        if let Lvalue::BitField {
            address,
            shift,
            width,
        } = place
        {
            return self.store_bits(address, *shift, *width, value, at, out);
        }
        if vt == ValueType::Boolean
            && let Lvalue::Memory(address) = place
        {
            out.push(Statement::Store {
                address: address.clone(),
                value: Expression::new(
                    K::Convert {
                        to: BOOL_BYTE,
                        value: Box::new(value),
                    },
                    Span::EMPTY,
                ),
                order: None,
            });
            return Ok(());
        }
        out.push(match place {
            Lvalue::BitField { .. } => unreachable!("written above"),
            Lvalue::Binding(b) => Statement::Assign {
                name: b.clone(),
                value,
                span: self.span(at),
            },
            Lvalue::Memory(address) => Statement::Store {
                address: address.clone(),
                value,
                order: order(vt),
            },
        });
        Ok(())
    }

    /// The address of an object.
    pub(crate) fn address(&self, place: &Lvalue) -> Expression {
        match place {
            Lvalue::Binding(b) => address_of_binding(b),
            // A bit-field has no address of its own; this is the byte it
            // starts in, for what takes the bytes holding it. A reference
            // to one, or `?:` choosing one, never takes it.
            Lvalue::Memory(address) | Lvalue::BitField { address, .. } => address.clone(),
        }
    }

    /// An operand's value as a prvalue scalar: an object's value read, an
    /// array's address. A class object has no scalar value.
    pub(crate) fn value(&mut self, op: Operand, at: usize) -> Result<(Expression, TypeId)> {
        match op {
            Operand::Value(e, t) => Ok((e, t)),
            Operand::Object(place, t, _) => {
                let c = self.p.sema.canonical(t);
                let u = self.p.sema.unqualified(c);
                match self.p.sema.ty(u).clone() {
                    Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                        let p = self.p.sema.intern(Type::Pointer(element));
                        Ok((self.address(&place), p))
                    }
                    // A function is its address.
                    Type::Function { .. } => {
                        let p = self.p.sema.intern(Type::Pointer(u));
                        Ok((self.address(&place), p))
                    }
                    _ => {
                        let e = self.load(&place, t, at)?;
                        let t = self.p.sema.unqualified(c);
                        Ok((e, t))
                    }
                }
            }
            Operand::Overload {
                candidates,
                explicit,
                object: None,
                ..
            } => self.sole_function(&candidates, explicit.as_deref(), at),
            Operand::Overload { .. } => {
                Err(self.unsupported(at, "a member function used as a value"))
            }
            Operand::Type(_) => Err(LowerError::at(at, "a type where a value is expected")),
            Operand::Braced(..) => Err(self.unsupported(at, "a braced list as a value")),
        }
    }

    /// An operand's value converted to the scalar type `to`.
    pub(crate) fn value_as(
        &mut self,
        op: Operand,
        to: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        let op = self.converted_object(op, to, at, out)?;
        let (e, from) = self.value(op, at)?;
        self.convert(e, from, to, at)
    }

    /// A class object converted to the type `to` that is not a class, by
    /// its class's conversion function: the function's result. Another
    /// operand as it is.
    pub(crate) fn converted_object(
        &mut self,
        op: Operand,
        to: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        // A function's name, for a pointer to a function: the address of
        // the one of its type.
        if let Operand::Overload {
            candidates,
            explicit,
            object: None,
            ..
        } = &op
            && let Some((address, pointer)) =
                self.overload_for(candidates, explicit.as_deref(), to, at)?
        {
            return Ok(Operand::Value(address, pointer));
        }
        let Operand::Object(place, t, category) = &op else {
            return Ok(op);
        };
        let from = self.bare(*t);
        let to_bare = self.bare(to);
        if from == to_bare || !self.p.is_class(from) || self.p.is_class(to_bare) {
            return Ok(op);
        }
        let Some((f, env)) = self.p.sema.conversion_function(*t, *category, to_bare) else {
            return Ok(op);
        };
        let address = self.address(place);
        let this = self.adjusted_this(address, from, f, at)?;
        // A virtual one runs the object's final overrider.
        let dynamic = self.is_virtual(f);
        self.invoke(f, env, Some(this), vec![], dynamic, at, out)
    }

    /// A scalar of type `from` converted to type `to`, as an implicit
    /// conversion or `static_cast` converts it.
    pub(crate) fn convert(
        &mut self,
        e: Expression,
        from: TypeId,
        to: TypeId,
        at: usize,
    ) -> Result<Expression> {
        let from_bare = self.bare(from);
        let to_bare = self.bare(to);
        if from_bare == to_bare {
            return Ok(e);
        }
        let a = self.scalar_of(from_bare, at)?;
        let b = self.scalar_of(to_bare, at)?;
        if let (Type::Pointer(p), Type::Pointer(q)) = (
            self.p.sema.ty(from_bare).clone(),
            self.p.sema.ty(to_bare).clone(),
        ) && let Some(path) = self.base_path(p, q)
            && (path.offset != 0 || path.virtual_base.is_some())
        {
            // A derived class's address as its base's: the base's
            // offset added, a null pointer kept null.
            let e = match path.virtual_base {
                Some(v) => self.base_address(
                    e,
                    super::base_path::BasePath {
                        virtual_base: Some(v),
                        offset: 0,
                    },
                    at,
                )?,
                None => e,
            };
            if path.offset == 0 {
                return Ok(e);
            }
            return self.moved_pointer(e, path.offset, BinaryOp::Add, at);
        }
        Ok(match (a, b) {
            (a, b) if a == b => e,
            (ValueType::Fixed { .. }, ValueType::Boolean) => {
                binary(BinaryOp::NotEqual, e, constant(0, a, at)?)
            }
            (ValueType::Pointer, ValueType::Boolean) => {
                binary(BinaryOp::NotEqual, e, constant(0, a, at)?)
            }
            // Compared with a zero of its own width.
            (ValueType::Float | ValueType::Float32, ValueType::Boolean) => binary(
                BinaryOp::NotEqual,
                e,
                Expression::new(K::Zero(a), Span::EMPTY),
            ),
            // An integer to a floating type, rounded as the hardware
            // rounds it; a floating value to an integer type, truncated
            // ([conv.fpint]).
            (
                ValueType::Fixed { .. } | ValueType::Boolean,
                ValueType::Float | ValueType::Float32,
            )
            | (ValueType::Float | ValueType::Float32, ValueType::Fixed { .. })
            // Between floating types: rounded to `float`, exact to
            // `double`.
            | (ValueType::Float, ValueType::Float32)
            | (ValueType::Float32, ValueType::Float) => Expression::new(
                K::Convert {
                    to: b,
                    value: Box::new(e),
                },
                Span::EMPTY,
            ),
            (
                ValueType::Fixed { .. } | ValueType::Boolean | ValueType::Pointer,
                ValueType::Fixed { .. },
            )
            | (ValueType::Fixed { .. }, ValueType::Pointer) => Expression::new(
                K::Convert {
                    to: b,
                    value: Box::new(e),
                },
                Span::EMPTY,
            ),
            (ValueType::Boolean, ValueType::Pointer) => Expression::new(
                K::Convert {
                    to: b,
                    value: Box::new(Expression::new(
                        K::Convert {
                            to: address_integer(),
                            value: Box::new(e),
                        },
                        Span::EMPTY,
                    )),
                },
                Span::EMPTY,
            ),
            _ => {
                let f = self.p.sema.spelling(from);
                let t = self.p.sema.spelling(to);
                return Err(self.unsupported(at, &format!("converting `{f}` to `{t}`")));
            }
        })
    }

    /// A pointer moved by `offset` bytes, `op` adding or subtracting,
    /// unless it is null: the offset is multiplied by whether it is not.
    pub(crate) fn moved_pointer(
        &mut self,
        e: Expression,
        offset: u64,
        op: BinaryOp,
        at: usize,
    ) -> Result<Expression> {
        let null = constant(0, ValueType::Pointer, at)?;
        let present = Expression::new(
            K::Convert {
                to: offset_integer(),
                value: Box::new(binary(BinaryOp::NotEqual, e.clone(), null)),
            },
            Span::EMPTY,
        );
        let bytes = binary(
            BinaryOp::Multiply,
            present,
            constant(offset as i128, offset_integer(), at)?,
        );
        Ok(binary(op, e, bytes))
    }

    /// A scalar operand as a condition.
    pub(crate) fn truth(
        &mut self,
        op: Operand,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        let bool_ = self.builtin(Builtin::Bool);
        self.value_as(op, bool_, at, out)
    }

    /// The offset of class `base` in class `derived`, when `base` is a
    /// base of it (possibly indirect, not through a virtual base, which
    /// [`base_path`](Self::base_path) reaches); none when the types
    /// are not both classes or are not so related.
    pub(crate) fn base_offset(
        &mut self,
        derived: TypeId,
        base: TypeId,
        at: usize,
    ) -> Result<Option<u64>> {
        let (Some(d), Some(b)) = (self.class_definition(derived), self.class_definition(base))
        else {
            return Ok(None);
        };
        if let Some(offset) = self.static_offset(d, b) {
            return Ok(Some(offset));
        }
        if self.base_path(derived, base).is_some() {
            return Err(self.unsupported(at, "this conversion to a virtual base"));
        }
        Ok(None)
    }

    /// The definition of the class `t` names, when it is a class.
    pub(crate) fn class_definition(&mut self, t: TypeId) -> Option<crate::sema::EntityId> {
        let b = self.bare(t);
        let r = self.p.sema.record_of(b)?;
        let def = self.p.sema.definition(r)?;
        self.p.sema.instantiate_members(def);
        Some(def)
    }
}
