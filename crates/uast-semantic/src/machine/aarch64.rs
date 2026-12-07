use super::flags;
use super::{
    ArmCondition, BitOp, Comparison, ControlEffect, Effect, InstructionView, IsaSemantics,
    Location, Operand, RegisterRef, ShiftKind, Target, Transfer, UnaryBitOp, Value,
};
use uast_core::ByteOrder;

/// The lifting table for AArch64 (Arm A64).
pub(crate) struct AArch64 {
    pub(crate) order: ByteOrder,
}

fn number(text: &str) -> Option<u8> {
    text.parse().ok().filter(|n| *n < 32)
}

impl AArch64 {
    /// `operand`, reshaped by a shift or extend operand after it.
    fn shifted(&self, operand: &Operand, shift: Option<&Operand>, bits: u16) -> Option<Value> {
        let value = self.value(operand, bits)?;
        let Some(Operand::Shift(kind, amount)) = shift else {
            return Some(value.zero_extend(bits));
        };
        let amount = amount.unwrap_or(0);
        let by = |op, value: Value| {
            Value::binary(op, value.zero_extend(bits), Value::constant(amount, bits))
        };
        Some(match kind {
            ShiftKind::ShiftLeft => by(BitOp::ShiftLeft, value),
            ShiftKind::LogicalShiftRight => by(BitOp::LogicalShiftRight, value),
            ShiftKind::ArithmeticShiftRight => by(BitOp::ArithmeticShiftRight, value),
            ShiftKind::RotateRight => by(BitOp::RotateRight, value),
            ShiftKind::ZeroExtend(from) => {
                by(BitOp::ShiftLeft, value.truncate(*from).zero_extend(bits))
            }
            ShiftKind::SignExtend(from) => {
                by(BitOp::ShiftLeft, value.truncate(*from).sign_extend(bits))
            }
        })
    }

    fn target(&self, operand: &Operand) -> Option<Target> {
        Some(match operand {
            Operand::Immediate(address) => Target::Address(*address as u64),
            Operand::Symbol(node, _) => Target::Symbol(*node),
            Operand::Register(name) => Target::Computed(self.read(name)?),
            _ => return None,
        })
    }

    /// The size in bytes, and whether the value is sign-extended, of a load or store
    /// mnemonic (`ldrsw`, `strh`, `ldur`).
    fn access_size(mnemonic: &str, register_bits: u16) -> Option<(u16, bool)> {
        let stem = mnemonic
            .strip_prefix("ldur")
            .or_else(|| mnemonic.strip_prefix("stur"))
            .or_else(|| mnemonic.strip_prefix("ldr"))
            .or_else(|| mnemonic.strip_prefix("str"))?;
        Some(match stem {
            "" => (register_bits / 8, false),
            "b" => (1, false),
            "h" => (2, false),
            "sb" => (1, true),
            "sh" => (2, true),
            "sw" => (4, true),
            _ => return None,
        })
    }

    fn load_store(&self, mnemonic: &str, operands: &[Operand]) -> Option<Effect> {
        let [Operand::Register(register), Operand::Memory(memory)] = operands else {
            return self.load_literal(mnemonic, operands);
        };
        let bits = self.bits_of(register)?;
        let (bytes, signed) = Self::access_size(mnemonic, bits)?;
        let (location, mut transfers) = self.access(memory, bytes)?;
        if mnemonic.starts_with("ld") {
            let loaded = Value::read(location);
            let value = if signed {
                loaded.sign_extend(bits)
            } else {
                loaded.zero_extend(bits)
            };
            transfers.extend(self.write(register, value)?);
        } else {
            let value = self.read(register)?.truncate(bytes * 8);
            transfers.push(Transfer::new(location, value));
        }
        Some(Effect::transfers(transfers))
    }

    /// `ldr x0, label`: a load from a pc-relative literal.
    fn load_literal(&self, mnemonic: &str, operands: &[Operand]) -> Option<Effect> {
        let [Operand::Register(register), address] = operands else {
            return None;
        };
        if !mnemonic.starts_with("ldr") {
            return None;
        }
        let bits = self.bits_of(register)?;
        let (bytes, signed) = Self::access_size(mnemonic, bits)?;
        let address = match address {
            Operand::Symbol(node, _) => Value::Symbol {
                node: *node,
                bits: 64,
            },
            Operand::Immediate(address) => Value::constant(*address, 64),
            _ => return None,
        };
        let loaded = Value::read(Location::memory(address, bytes, self.order));
        let value = if signed {
            loaded.sign_extend(bits)
        } else {
            loaded.zero_extend(bits)
        };
        Some(Effect::transfers(self.write(register, value)?))
    }

    /// `ldp`/`stp`: two registers at consecutive addresses.
    fn pair(&self, mnemonic: &str, operands: &[Operand]) -> Option<Effect> {
        let [
            Operand::Register(first),
            Operand::Register(second),
            Operand::Memory(memory),
        ] = operands
        else {
            return None;
        };
        let bits = self.bits_of(first)?;
        let signed = mnemonic == "ldpsw";
        let bytes = if signed { 4 } else { bits / 8 };
        let (address, mut transfers) = self.address(memory)?;
        let at = |offset: i64| {
            let address = if offset == 0 {
                address.clone()
            } else {
                Value::sum(address.clone(), Value::constant(offset, 64))
            };
            Location::memory(address, bytes, self.order)
        };
        for (register, offset) in [(first, 0), (second, i64::from(bytes))] {
            if mnemonic.starts_with("ld") {
                let loaded = Value::read(at(offset));
                let value = if signed {
                    loaded.sign_extend(bits)
                } else {
                    loaded
                };
                transfers.extend(self.write(register, value)?);
            } else {
                transfers.push(Transfer::new(at(offset), self.read(register)?));
            }
        }
        Some(Effect::transfers(transfers))
    }

    fn data(&self, mnemonic: &str, operands: &[Operand]) -> Option<Effect> {
        let destination = operands.first()?.as_register()?;
        let bits = self.bits_of(destination)?;
        let operand = |at: usize| -> Option<Value> {
            self.shifted(operands.get(at)?, operands.get(at + 1), bits)
        };
        let (op, setting) = match mnemonic {
            "add" => (BitOp::Add, false),
            "adds" => (BitOp::Add, true),
            "sub" => (BitOp::Subtract, false),
            "subs" => (BitOp::Subtract, true),
            "and" => (BitOp::And, false),
            "ands" => (BitOp::And, true),
            "orr" => (BitOp::Or, false),
            "eor" => (BitOp::Xor, false),
            "lsl" => (BitOp::ShiftLeft, false),
            "lsr" => (BitOp::LogicalShiftRight, false),
            "asr" => (BitOp::ArithmeticShiftRight, false),
            "ror" => (BitOp::RotateRight, false),
            "mul" => (BitOp::Multiply, false),
            "udiv" => (BitOp::UnsignedDivide, false),
            "sdiv" => (BitOp::SignedDivide, false),
            _ => return None,
        };
        let a = operand(1)?;
        let b = operand(2)?;
        let b = if matches!(
            op,
            BitOp::ShiftLeft
                | BitOp::LogicalShiftRight
                | BitOp::ArithmeticShiftRight
                | BitOp::RotateRight
        ) {
            // A register shift amount is taken modulo the width.
            Value::and(b, Value::constant(i64::from(bits) - 1, bits))
        } else {
            b
        };
        let r = Value::binary(op, a.clone(), b.clone());
        let mut transfers = self.write(destination, r.clone())?;
        if setting {
            transfers.extend(match op {
                BitOp::Add => flags::add(&a, &b, &r),
                BitOp::Subtract => flags::subtract(&a, &b, &r, false),
                _ => flags::logic(&r),
            });
        }
        Some(Effect::transfers(transfers))
    }

    fn condition(view: &InstructionView) -> Option<Value> {
        let modifier = view.modifiers.first()?;
        ArmCondition::from_name(modifier.trim_start_matches('.')).map(ArmCondition::test)
    }
}

impl IsaSemantics for AArch64 {
    fn word_bits(&self) -> u16 {
        64
    }

    fn byte_order(&self) -> ByteOrder {
        self.order
    }

    fn register(&self, name: &str) -> Option<RegisterRef> {
        match name {
            "sp" => return Some(RegisterRef::whole("sp", 64)),
            "wsp" => return Some(RegisterRef::slice("sp", 0, 32)),
            "xzr" => return Some(RegisterRef::whole("xzr", 64)),
            "wzr" => return Some(RegisterRef::slice("xzr", 0, 32)),
            "fp" => return Some(RegisterRef::whole("x29", 64)),
            "lr" => return Some(RegisterRef::whole("x30", 64)),
            _ => {}
        }
        let (prefix, rest) = name.split_at(1.min(name.len()));
        let n = number(rest)?;
        Some(match prefix {
            "x" => RegisterRef::whole(format!("x{n}"), 64),
            "w" => RegisterRef::slice(format!("x{n}"), 0, 32),
            "q" | "v" => RegisterRef::slice(format!("v{n}"), 0, 128),
            "d" => RegisterRef::slice(format!("v{n}"), 0, 64),
            "s" => RegisterRef::slice(format!("v{n}"), 0, 32),
            "h" => RegisterRef::slice(format!("v{n}"), 0, 16),
            "b" => RegisterRef::slice(format!("v{n}"), 0, 8),
            _ => return None,
        })
    }

    fn is_zero(&self, name: &str) -> bool {
        matches!(name, "xzr" | "wzr")
    }

    fn widened(&self, slice: &RegisterRef) -> Option<RegisterRef> {
        // A write to `w0` clears the top of `x0`; a write to `s0` clears the rest of
        // `v0`.
        (slice.offset == 0 && slice.bits < if slice.name.starts_with('v') { 128 } else { 64 }).then(
            || {
                let bits = if slice.name.starts_with('v') { 128 } else { 64 };
                RegisterRef::whole(slice.name.clone(), bits)
            },
        )
    }

    fn lift(&self, view: &InstructionView) -> Option<Effect> {
        let operands = view.operands.as_slice();
        let mnemonic = view.mnemonic.as_str();
        match (mnemonic, operands) {
            ("nop", []) => Some(Effect::transfers(Vec::new())),
            ("mov", [Operand::Register(destination), source]) => {
                let bits = self.bits_of(destination)?;
                let value = self.value(source, bits)?.zero_extend(bits);
                Some(Effect::transfers(self.write(destination, value)?))
            }
            (
                "movz" | "movn",
                [
                    Operand::Register(destination),
                    Operand::Immediate(value),
                    rest @ ..,
                ],
            ) => {
                let bits = self.bits_of(destination)?;
                let shift = match rest {
                    [Operand::Shift(ShiftKind::ShiftLeft, Some(shift))] => *shift,
                    [] => 0,
                    _ => return None,
                };
                let value = value.checked_shl(shift as u32)?;
                let value = if mnemonic == "movn" { !value } else { value };
                Some(Effect::transfers(
                    self.write(destination, Value::constant(value, bits))?,
                ))
            }
            (
                "movk",
                [
                    Operand::Register(destination),
                    Operand::Immediate(value),
                    rest @ ..,
                ],
            ) => {
                let shift = match rest {
                    [Operand::Shift(ShiftKind::ShiftLeft, Some(shift))] => *shift as u16,
                    [] => 0,
                    _ => return None,
                };
                let register = self.register(destination)?;
                if shift + 16 > register.bits {
                    return None;
                }
                let mut transfers = vec![Transfer::new(
                    Location::Register(RegisterRef::slice(register.name.clone(), shift, 16)),
                    Value::constant(*value, 16),
                )];
                // `movk w0` writes `w0`, which clears the top half of `x0`.
                if register.bits == 32 {
                    transfers.push(Transfer::new(
                        Location::Register(RegisterRef::slice(register.name, 32, 32)),
                        Value::constant(0, 32),
                    ));
                }
                Some(Effect::transfers(transfers))
            }
            ("mvn", [Operand::Register(destination), source, shift @ ..]) => {
                let bits = self.bits_of(destination)?;
                let value = Value::complement(self.shifted(source, shift.first(), bits)?);
                Some(Effect::transfers(self.write(destination, value)?))
            }
            ("neg" | "negs", [Operand::Register(destination), source, shift @ ..]) => {
                let bits = self.bits_of(destination)?;
                let a = Value::constant(0, bits);
                let b = self.shifted(source, shift.first(), bits)?;
                let r = Value::negate(b.clone());
                let mut transfers = self.write(destination, r.clone())?;
                if mnemonic == "negs" {
                    transfers.extend(flags::subtract(&a, &b, &r, false));
                }
                Some(Effect::transfers(transfers))
            }
            ("cmp" | "cmn" | "tst", [Operand::Register(left), right, shift @ ..]) => {
                let bits = self.bits_of(left)?;
                let a = self.read(left)?;
                let b = self.shifted(right, shift.first(), bits)?;
                Some(Effect::transfers(match mnemonic {
                    "cmp" => {
                        let r = Value::subtract(a.clone(), b.clone());
                        flags::subtract(&a, &b, &r, false)
                    }
                    "cmn" => {
                        let r = Value::sum(a.clone(), b.clone());
                        flags::add(&a, &b, &r)
                    }
                    _ => flags::logic(&Value::and(a, b)),
                }))
            }
            (
                "madd" | "msub",
                [
                    Operand::Register(d),
                    Operand::Register(n),
                    Operand::Register(m),
                    Operand::Register(a),
                ],
            ) => {
                let product = Value::binary(BitOp::Multiply, self.read(n)?, self.read(m)?);
                let a = self.read(a)?;
                let r = if mnemonic == "madd" {
                    Value::sum(a, product)
                } else {
                    Value::subtract(a, product)
                };
                Some(Effect::transfers(self.write(d, r)?))
            }
            (
                "sxtb" | "sxth" | "sxtw" | "uxtb" | "uxth",
                [Operand::Register(d), Operand::Register(n)],
            ) => {
                let bits = self.bits_of(d)?;
                let from = match &mnemonic[3..] {
                    "b" => 8,
                    "h" => 16,
                    _ => 32,
                };
                let value = self.read(n)?.truncate(from);
                let value = if mnemonic.starts_with('s') {
                    value.sign_extend(bits)
                } else {
                    value.zero_extend(bits)
                };
                Some(Effect::transfers(self.write(d, value)?))
            }
            ("rev", [Operand::Register(d), Operand::Register(n)]) => {
                let value = Value::unary(UnaryBitOp::ByteSwap, self.read(n)?);
                Some(Effect::transfers(self.write(d, value)?))
            }
            ("adr", [Operand::Register(d), target]) => {
                let value = match target {
                    Operand::Symbol(node, _) => Value::Symbol {
                        node: *node,
                        bits: 64,
                    },
                    Operand::Immediate(address) => Value::constant(*address, 64),
                    _ => return None,
                };
                Some(Effect::transfers(self.write(d, value)?))
            }
            ("adrp", [Operand::Register(d), target]) => {
                let value = match target {
                    Operand::Symbol(node, _) => Value::and(
                        Value::Symbol {
                            node: *node,
                            bits: 64,
                        },
                        Value::constant(!0xfff, 64),
                    ),
                    Operand::Immediate(address) => Value::constant(*address, 64),
                    _ => return None,
                };
                Some(Effect::transfers(self.write(d, value)?))
            }
            ("ldp" | "stp" | "ldpsw", _) => self.pair(mnemonic, operands),
            (_, _)
                if mnemonic.starts_with("ldr")
                    || mnemonic.starts_with("str")
                    || mnemonic.starts_with("ldur")
                    || mnemonic.starts_with("stur") =>
            {
                self.load_store(mnemonic, operands)
            }
            ("b", [target]) => {
                let effect = Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new());
                Some(match Self::condition(view) {
                    Some(guard) => effect.guarded(guard),
                    None if view.modifiers.is_empty() => effect,
                    None => return None,
                })
            }
            ("bl", [target]) => {
                let link = self.write("x30", Value::NextAddress { bits: 64 })?;
                Some(Effect::control(
                    ControlEffect::Call(self.target(target)?),
                    link,
                ))
            }
            ("blr", [Operand::Register(register)]) => {
                let target = Target::Computed(self.read(register)?);
                let link = self.write("x30", Value::NextAddress { bits: 64 })?;
                Some(Effect::control(ControlEffect::Call(target), link))
            }
            ("br", [Operand::Register(register)]) => Some(Effect::control(
                ControlEffect::Jump(Target::Computed(self.read(register)?)),
                Vec::new(),
            )),
            ("ret", []) => Some(Effect::control(
                ControlEffect::Return(self.read("x30")?),
                Vec::new(),
            )),
            ("ret", [Operand::Register(register)]) => Some(Effect::control(
                ControlEffect::Return(self.read(register)?),
                Vec::new(),
            )),
            ("cbz" | "cbnz", [Operand::Register(register), target]) => {
                let zero = self.read(register)?.is_zero();
                let guard = if mnemonic == "cbz" {
                    zero
                } else {
                    Value::equal(zero, Value::bit(false))
                };
                Some(
                    Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new())
                        .guarded(guard),
                )
            }
            ("tbz" | "tbnz", [Operand::Register(register), Operand::Immediate(bit), target]) => {
                let bits = self.bits_of(register)?;
                let tested = Value::and(
                    Value::binary(
                        BitOp::LogicalShiftRight,
                        self.read(register)?,
                        Value::constant(*bit, bits),
                    ),
                    Value::constant(1, bits),
                );
                let comparison = if mnemonic == "tbz" {
                    Comparison::Equal
                } else {
                    Comparison::NotEqual
                };
                let guard = Value::compare(comparison, tested, Value::constant(0, bits));
                Some(
                    Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new())
                        .guarded(guard),
                )
            }
            ("svc", [_]) => Some(Effect::control(ControlEffect::SystemCall, Vec::new())),
            ("brk", [_]) => Some(Effect::control(ControlEffect::Breakpoint, Vec::new())),
            ("udf" | "hlt", _) => Some(Effect::control(ControlEffect::Halt, Vec::new())),
            _ => self
                .data(mnemonic, operands)
                .or_else(|| self.select(mnemonic, view)),
        }
    }
}

impl AArch64 {
    /// `csel`, `csinc`, `csinv`, `csneg`, and their aliases `cset`, `csetm`, `cinc`,
    /// `cinv`, `cneg`: a choice on a condition code, which the reader leaves as a
    /// symbol operand.
    fn select(&self, mnemonic: &str, view: &InstructionView) -> Option<Effect> {
        let operands = view.operands.as_slice();
        let condition = |operand: &Operand| match operand {
            Operand::Symbol(_, code) => ArmCondition::from_name(code).map(ArmCondition::test),
            _ => None,
        };
        let (destination, condition, then, otherwise) = match (mnemonic, operands) {
            (
                "csel" | "csinc" | "csinv" | "csneg",
                [
                    Operand::Register(d),
                    Operand::Register(n),
                    Operand::Register(m),
                    code,
                ],
            ) => {
                let bits = self.bits_of(d)?;
                let m = self.read(m)?;
                let otherwise = match mnemonic {
                    "csel" => m,
                    "csinc" => Value::sum(m, Value::constant(1, bits)),
                    "csinv" => Value::complement(m),
                    _ => Value::negate(m),
                };
                (d, condition(code)?, self.read(n)?, otherwise)
            }
            ("cset" | "csetm", [Operand::Register(d), code]) => {
                let bits = self.bits_of(d)?;
                let set = if mnemonic == "cset" { 1 } else { -1 };
                (
                    d,
                    condition(code)?,
                    Value::constant(set, bits),
                    Value::constant(0, bits),
                )
            }
            ("cinc" | "cinv" | "cneg", [Operand::Register(d), Operand::Register(n), code]) => {
                let bits = self.bits_of(d)?;
                let n = self.read(n)?;
                let changed = match mnemonic {
                    "cinc" => Value::sum(n.clone(), Value::constant(1, bits)),
                    "cinv" => Value::complement(n.clone()),
                    _ => Value::negate(n.clone()),
                };
                (d, condition(code)?, changed, n)
            }
            _ => return None,
        };
        Some(Effect::transfers(self.write(
            destination,
            Value::select(condition, then, otherwise),
        )?))
    }
}
