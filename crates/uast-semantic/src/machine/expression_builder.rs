use super::data_globals::{Part, SymbolUse};
use super::{
    BitOp, Comparison, LaneOp, Location, RegisterRef, TranslationError, UnaryBitOp, Value,
};
use crate::Place;
use crate::{
    BinaryOp, Expression, ExpressionKind, Literal, Signedness, Statement, UnaryOp, ValueType,
};
use std::collections::{BTreeMap, HashMap};
use uast_core::{NodeId, Span};

/// Turns the values and writes of one lifted instruction into semantic expressions
/// and statements (plan step L5b).
///
/// Registers are variables of type `Fixed` as wide as the widest slice the program
/// names of them, unsigned; a flag is a one-bit variable `flag_zero`; memory is reached
/// through `Load` and `Store` at an address converted to a `Pointer`. Every value is
/// unsigned, and an operation that reads its operands as signed converts them.
pub(crate) struct ExpressionBuilder<'a> {
    /// The width of each register, by name.
    pub(crate) widths: &'a BTreeMap<String, u16>,
    /// The data objects operands name.
    pub(crate) symbols: &'a HashMap<NodeId, SymbolUse>,
    /// The instruction being translated, for errors.
    pub(crate) instruction: usize,
    pub(crate) span: Span,
}

pub(crate) fn unsigned(bits: u16) -> ValueType {
    ValueType::Fixed {
        bits,
        signedness: Signedness::Unsigned,
    }
}

fn signed(bits: u16) -> ValueType {
    ValueType::Fixed {
        bits,
        signedness: Signedness::Signed,
    }
}

/// The variable holding `flag`.
pub(crate) fn flag_name(flag: super::Flag) -> String {
    format!("flag_{}", flag.name())
}

fn mask(bits: u16) -> u128 {
    if bits >= 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    }
}

impl ExpressionBuilder<'_> {
    fn expression(&self, kind: ExpressionKind) -> Expression {
        Expression::new(kind, self.span)
    }

    /// The unsigned constant `value`, `bits` wide.
    pub(crate) fn constant(&self, value: u128, bits: u16) -> Expression {
        self.expression(ExpressionKind::Literal(Literal::Fixed {
            value: (value & mask(bits)).to_string(),
            bits,
            signedness: Signedness::Unsigned,
        }))
    }

    pub(crate) fn name(&self, name: &str) -> Expression {
        self.expression(ExpressionKind::Name(name.to_string()))
    }

    pub(crate) fn binary(&self, op: BinaryOp, left: Expression, right: Expression) -> Expression {
        self.expression(ExpressionKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    fn unary(&self, op: UnaryOp, operand: Expression) -> Expression {
        self.expression(ExpressionKind::Unary {
            op,
            operand: Box::new(operand),
        })
    }

    pub(crate) fn convert(&self, to: ValueType, value: Expression) -> Expression {
        self.expression(ExpressionKind::Convert {
            to,
            value: Box::new(value),
        })
    }

    /// The width of the whole register `name`.
    fn width(&self, name: &str) -> Result<u16, TranslationError> {
        let bits = self.widths.get(name).copied().unwrap_or(64);
        if bits > 128 {
            return Err(TranslationError::Width {
                instruction: self.instruction,
            });
        }
        Ok(bits)
    }

    /// A one-bit value as a Boolean condition.
    pub(crate) fn condition(&self, value: Expression) -> Expression {
        self.convert(ValueType::Boolean, value)
    }

    /// What `value` computes, as an unsigned `Fixed` expression of its width.
    pub(crate) fn value(&self, value: &Value) -> Result<Expression, TranslationError> {
        let instruction = self.instruction;
        Ok(match value {
            Value::Constant { value, bits } => self.constant(u128::from(*value), *bits),
            Value::Read(location) => self.read(location)?,
            Value::Binary { op, left, right } => {
                let bits = left.bits();
                let a = self.value(left)?;
                let b = self.value(right)?;
                let as_signed = |op: BinaryOp, a: Expression, b: Expression| {
                    let value = self.binary(
                        op,
                        self.convert(signed(bits), a),
                        self.convert(signed(bits), b),
                    );
                    self.convert(unsigned(bits), value)
                };
                match op {
                    BitOp::Add => self.binary(BinaryOp::Add, a, b),
                    BitOp::Subtract => self.binary(BinaryOp::Subtract, a, b),
                    BitOp::Multiply => self.binary(BinaryOp::Multiply, a, b),
                    BitOp::UnsignedDivide => self.binary(BinaryOp::Divide, a, b),
                    BitOp::SignedDivide => as_signed(BinaryOp::Divide, a, b),
                    BitOp::UnsignedRemainder => self.binary(BinaryOp::Remainder, a, b),
                    BitOp::SignedRemainder => as_signed(BinaryOp::Remainder, a, b),
                    BitOp::And => self.binary(BinaryOp::BitAnd, a, b),
                    BitOp::Or => self.binary(BinaryOp::BitOr, a, b),
                    BitOp::Xor => self.binary(BinaryOp::BitXor, a, b),
                    BitOp::ShiftLeft => self.binary(BinaryOp::ShiftLeft, a, b),
                    BitOp::LogicalShiftRight => self.binary(BinaryOp::ShiftRight, a, b),
                    BitOp::ArithmeticShiftRight => self.convert(
                        unsigned(bits),
                        self.binary(BinaryOp::ShiftRight, self.convert(signed(bits), a), b),
                    ),
                    BitOp::RotateRight => {
                        if !bits.is_power_of_two() {
                            return Err(TranslationError::Width { instruction });
                        }
                        // (a >> (b & (w-1))) | (a << ((w - b) & (w-1))): no shift reaches
                        // the width, and a rotation by zero gives `a | a`.
                        let low = u128::from(bits - 1);
                        let right = self.binary(
                            BinaryOp::ShiftRight,
                            a.clone(),
                            self.binary(BinaryOp::BitAnd, b.clone(), self.constant(low, bits)),
                        );
                        let back = self.binary(
                            BinaryOp::Subtract,
                            self.constant(u128::from(bits), bits),
                            b,
                        );
                        let left = self.binary(
                            BinaryOp::ShiftLeft,
                            a,
                            self.binary(BinaryOp::BitAnd, back, self.constant(low, bits)),
                        );
                        self.binary(BinaryOp::BitOr, right, left)
                    }
                }
            }
            Value::Unary { op, operand } => {
                let bits = operand.bits();
                let a = self.value(operand)?;
                match op {
                    UnaryBitOp::Not => self.unary(UnaryOp::BitNot, a),
                    UnaryBitOp::Negate => self.unary(UnaryOp::Negate, a),
                    UnaryBitOp::ByteSwap => {
                        let bytes = bits / 8;
                        let mut swapped: Option<Expression> = None;
                        for index in 0..bytes {
                            let byte = self.binary(
                                BinaryOp::BitAnd,
                                self.binary(
                                    BinaryOp::ShiftRight,
                                    a.clone(),
                                    self.constant(u128::from(index * 8), bits),
                                ),
                                self.constant(0xff, bits),
                            );
                            let placed = self.binary(
                                BinaryOp::ShiftLeft,
                                byte,
                                self.constant(u128::from((bytes - 1 - index) * 8), bits),
                            );
                            swapped = Some(match swapped {
                                None => placed,
                                Some(sum) => self.binary(BinaryOp::BitOr, sum, placed),
                            });
                        }
                        swapped.unwrap_or(a)
                    }
                }
            }
            Value::Compare { op, left, right } => {
                let bits = left.bits();
                let a = self.value(left)?;
                let b = self.value(right)?;
                let (op, a, b) = match op {
                    Comparison::Equal => (BinaryOp::Equal, a, b),
                    Comparison::NotEqual => (BinaryOp::NotEqual, a, b),
                    Comparison::UnsignedLess => (BinaryOp::Less, a, b),
                    Comparison::UnsignedLessOrEqual => (BinaryOp::LessEqual, a, b),
                    Comparison::SignedLess => (
                        BinaryOp::Less,
                        self.convert(signed(bits), a),
                        self.convert(signed(bits), b),
                    ),
                    Comparison::SignedLessOrEqual => (
                        BinaryOp::LessEqual,
                        self.convert(signed(bits), a),
                        self.convert(signed(bits), b),
                    ),
                };
                self.convert(unsigned(1), self.binary(op, a, b))
            }
            Value::Lanes {
                op,
                lanes,
                left,
                right,
            } => {
                // Each side as a vector of its lanes, the operation lane by lane, and
                // the result's bits as a number again.
                let bits = left.bits();
                if *lanes == 0 || bits % lanes != 0 {
                    return Err(TranslationError::Width { instruction });
                }
                let vector = ValueType::Vector {
                    lanes: *lanes,
                    bits: bits / lanes,
                    signedness: if op.is_signed() {
                        Signedness::Signed
                    } else {
                        Signedness::Unsigned
                    },
                };
                let a = self.convert(vector, self.value(left)?);
                let b = if op.is_shift() {
                    self.value(right)?
                } else {
                    self.convert(vector, self.value(right)?)
                };
                let op = match op {
                    LaneOp::Bit(BitOp::Add) => BinaryOp::Add,
                    LaneOp::Bit(BitOp::Subtract) => BinaryOp::Subtract,
                    LaneOp::Bit(BitOp::Multiply) => BinaryOp::Multiply,
                    LaneOp::Bit(BitOp::And) => BinaryOp::BitAnd,
                    LaneOp::Bit(BitOp::Or) => BinaryOp::BitOr,
                    LaneOp::Bit(BitOp::Xor) => BinaryOp::BitXor,
                    LaneOp::Bit(BitOp::ShiftLeft) => BinaryOp::ShiftLeft,
                    LaneOp::Bit(BitOp::LogicalShiftRight | BitOp::ArithmeticShiftRight) => {
                        BinaryOp::ShiftRight
                    }
                    LaneOp::Compare(Comparison::Equal) => BinaryOp::Equal,
                    LaneOp::Compare(Comparison::NotEqual) => BinaryOp::NotEqual,
                    LaneOp::Compare(Comparison::UnsignedLess | Comparison::SignedLess) => {
                        BinaryOp::Less
                    }
                    LaneOp::Compare(
                        Comparison::UnsignedLessOrEqual | Comparison::SignedLessOrEqual,
                    ) => BinaryOp::LessEqual,
                    LaneOp::Bit(_) => return Err(TranslationError::Width { instruction }),
                };
                self.convert(unsigned(bits), self.binary(op, a, b))
            }
            Value::ZeroExtend { value, bits } | Value::Truncate { value, bits } => {
                self.convert(unsigned(*bits), self.value(value)?)
            }
            Value::SignExtend { value, bits } => {
                let narrow = self.convert(signed(value.bits()), self.value(value)?);
                self.convert(unsigned(*bits), narrow)
            }
            Value::Select {
                condition,
                then,
                otherwise,
            } => {
                // (then & m) | (otherwise & ~m), where m is all ones when the condition
                // is set.
                let bits = then.bits();
                let set = self.convert(unsigned(bits), self.value(condition)?);
                let all = self.unary(UnaryOp::Negate, set);
                let then = self.binary(BinaryOp::BitAnd, self.value(then)?, all.clone());
                let otherwise = self.binary(
                    BinaryOp::BitAnd,
                    self.value(otherwise)?,
                    self.unary(UnaryOp::BitNot, all),
                );
                self.binary(BinaryOp::BitOr, then, otherwise)
            }
            // Any bits will do.
            Value::Undefined { bits } => self.constant(0, *bits),
            Value::Symbol { node, bits } => match self.symbols.get(node) {
                Some(symbol) if symbol.part == Part::Whole => self.symbol(symbol, *bits),
                _ => return Err(TranslationError::Address { instruction }),
            },
            Value::Relocation { node, bits } => match self.symbols.get(node) {
                Some(symbol) => self.symbol(symbol, *bits),
                None => return Err(TranslationError::Address { instruction }),
            },
            Value::InstructionAddress { .. } | Value::NextAddress { .. } => {
                return Err(TranslationError::Address { instruction });
            }
        })
    }

    /// The part of a data object's address an operand names, `bits` wide: the
    /// address of the global holding it, as a number.
    fn symbol(&self, symbol: &SymbolUse, bits: u16) -> Expression {
        let address = self.expression(ExpressionKind::Address(Place {
            root: symbol.global.clone(),
            path: vec![],
        }));
        let mut address = self.convert(unsigned(bits), address);
        if symbol.offset != 0 {
            address = self.binary(
                BinaryOp::Add,
                address,
                self.constant(symbol.offset as i128 as u128, bits),
            );
        }
        let low = |low: u16, is_signed: bool| {
            let part = self.convert(unsigned(low), address.clone());
            if is_signed {
                self.convert(unsigned(bits), self.convert(signed(low), part))
            } else {
                self.convert(unsigned(bits), part)
            }
        };
        match symbol.part {
            Part::Whole => address,
            Part::Low { bits: n, signed } => low(n, signed),
            Part::High { bits: n, signed } => {
                self.binary(BinaryOp::Subtract, address.clone(), low(n, signed))
            }
            Part::Upper16 => {
                let shifted = self.binary(BinaryOp::ShiftRight, address, self.constant(16, bits));
                self.convert(unsigned(bits), self.convert(unsigned(16), shifted))
            }
        }
    }

    /// What `location` holds.
    fn read(&self, location: &Location) -> Result<Expression, TranslationError> {
        Ok(match location {
            Location::Register(register) => self.register(register)?,
            Location::Flag(flag) => self.name(&flag_name(*flag)),
            Location::Memory {
                address,
                bytes,
                order,
            } => self.expression(ExpressionKind::Load {
                value_type: unsigned(bytes * 8),
                address: Box::new(self.convert(ValueType::Pointer, self.value(address)?)),
                order: *order,
            }),
        })
    }

    fn register(&self, register: &RegisterRef) -> Result<Expression, TranslationError> {
        let width = self.width(&register.name)?;
        let whole = self.name(&register.name);
        if register.offset == 0 && register.bits == width {
            return Ok(whole);
        }
        let shifted = if register.offset == 0 {
            whole
        } else {
            self.binary(
                BinaryOp::ShiftRight,
                whole,
                self.constant(u128::from(register.offset), width),
            )
        };
        Ok(self.convert(unsigned(register.bits), shifted))
    }

    /// The statement writing `value`, already an expression of the location's width,
    /// to `location`; to memory at `address` when given, which is the location's
    /// address already worked out as a `Pointer`.
    pub(crate) fn write(
        &self,
        location: &Location,
        value: Expression,
        address: Option<Expression>,
    ) -> Result<Statement, TranslationError> {
        Ok(match location {
            Location::Register(register) => {
                let width = self.width(&register.name)?;
                let value = if register.offset == 0 && register.bits == width {
                    value
                } else {
                    // Keep the bits outside the slice.
                    let slice = mask(register.bits) << register.offset;
                    let kept = self.binary(
                        BinaryOp::BitAnd,
                        self.name(&register.name),
                        self.constant(!slice, width),
                    );
                    let placed = self.binary(
                        BinaryOp::ShiftLeft,
                        self.convert(unsigned(width), value),
                        self.constant(u128::from(register.offset), width),
                    );
                    self.binary(BinaryOp::BitOr, kept, placed)
                };
                Statement::Assign {
                    name: register.name.clone(),
                    value,
                    span: self.span,
                }
            }
            Location::Flag(flag) => Statement::Assign {
                name: flag_name(*flag),
                value,
                span: self.span,
            },
            Location::Memory {
                address: computed,
                order,
                ..
            } => Statement::Store {
                address: match address {
                    Some(address) => address,
                    None => self.convert(ValueType::Pointer, self.value(computed)?),
                },
                value,
                order: *order,
            },
        })
    }
}
