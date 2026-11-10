use super::{
    BitOp, Comparison, ControlEffect, Effect, InstructionView, IsaSemantics, Operand, RegisterRef,
    Target, Transfer, Value,
};
use uast_core::ByteOrder;

/// The lifting table for MIPS32 and MIPS64 (before release 6's compact branches).
///
/// Every branch and jump here has a delay slot: the instruction after it runs before
/// control moves, which [`Effect::delay_slot`] states. A call's return address is
/// therefore the instruction after the slot.
pub(crate) struct Mips {
    /// 32 or 64.
    pub(crate) bits: u16,
    pub(crate) order: ByteOrder,
}

/// The general registers' conventional names, by number.
const NAMES: [&str; 32] = [
    "zero", "at", "v0", "v1", "a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3", "t4", "t5", "t6",
    "t7", "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "t8", "t9", "k0", "k1", "gp", "sp", "fp",
    "ra",
];

fn number(name: &str) -> Option<usize> {
    if name == "s8" {
        return Some(30);
    }
    NAMES
        .iter()
        .position(|known| *known == name)
        .or_else(|| name.parse().ok().filter(|n| *n < 32))
}

impl Mips {
    fn target(&self, operand: &Operand) -> Option<Target> {
        Some(match operand {
            Operand::Immediate(address) => {
                Target::Address(*address as u64 & (u64::MAX >> (64 - self.bits)))
            }
            Operand::Symbol(node, _) => Target::Symbol(*node),
            _ => return None,
        })
    }

    /// The return address a call saves: past the delay slot.
    fn return_address(&self) -> Value {
        Value::sum(
            Value::NextAddress { bits: self.bits },
            Value::constant(4, self.bits),
        )
    }

    fn delayed(mut effect: Effect) -> Effect {
        effect.delay_slot = true;
        effect
    }

    fn call(&self, link: &str, target: Target) -> Option<Effect> {
        Some(Self::delayed(Effect::control(
            ControlEffect::Call(target),
            self.write(link, self.return_address())?,
        )))
    }

    /// An `rd := op(rs, rt)` operation. A 32-bit operation on MIPS64 (`addu`, `sll`)
    /// works on the low halves and sign-extends, as the `d` forms do not.
    fn operation(&self, op: BitOp, doubleword: bool, operands: &[Operand]) -> Option<Effect> {
        let (d, a, b) = match operands {
            [Operand::Register(d), a, b] => (d, a, b),
            [Operand::Register(d), b] => (d, &operands[0], b),
            _ => return None,
        };
        let width = if doubleword { 64 } else { 32 };
        let a = self.narrowed(a, width)?;
        let mut b = self.narrowed(b, width)?;
        let shift = matches!(
            op,
            BitOp::ShiftLeft | BitOp::LogicalShiftRight | BitOp::ArithmeticShiftRight
        );
        if shift {
            b = Value::and(b, Value::constant(i64::from(width) - 1, width));
        }
        let r = Value::binary(op, a, b);
        // `andi`, `ori` and `xori` zero-extend their constant, which `value` gives as
        // written; the result is sign-extended only for arithmetic.
        let r = r.sign_extend(self.bits);
        Some(Effect::transfers(self.write(d, r)?))
    }

    /// `operand` at `width` bits: a constant made at that width, anything else read
    /// and cut to it.
    fn narrowed(&self, operand: &Operand, width: u16) -> Option<Value> {
        match operand {
            Operand::Immediate(value) => Some(Value::constant(*value, width)),
            _ => Some(self.value(operand, self.bits)?.truncate(width)),
        }
    }

    fn set_if(&self, comparison: Comparison, operands: &[Operand]) -> Option<Effect> {
        let [Operand::Register(d), a, b] = operands else {
            return None;
        };
        let r = Value::compare(
            comparison,
            self.value(a, self.bits)?,
            self.value(b, self.bits)?,
        );
        Some(Effect::transfers(self.write(d, r.zero_extend(self.bits))?))
    }

    fn branch(&self, comparison: Comparison, swap: bool, operands: &[Operand]) -> Option<Effect> {
        let (a, b, target) = match operands {
            [a, b, target] => (self.value(a, self.bits)?, self.value(b, self.bits)?, target),
            [a, target] => (
                self.value(a, self.bits)?,
                Value::constant(0, self.bits),
                target,
            ),
            _ => return None,
        };
        let (a, b) = if swap { (b, a) } else { (a, b) };
        Some(Self::delayed(
            Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new())
                .guarded(Value::compare(comparison, a, b)),
        ))
    }

    fn load_store(&self, mnemonic: &str, operands: &[Operand]) -> Option<Effect> {
        let [Operand::Register(register), Operand::Memory(memory)] = operands else {
            return None;
        };
        let (load, bytes, signed) = match mnemonic {
            "lb" => (true, 1, true),
            "lh" => (true, 2, true),
            "lw" => (true, 4, true),
            "ld" => (true, 8, true),
            "lbu" => (true, 1, false),
            "lhu" => (true, 2, false),
            "lwu" => (true, 4, false),
            "lwc1" => (true, 4, false),
            "ldc1" => (true, 8, false),
            "sb" => (false, 1, false),
            "sh" => (false, 2, false),
            "sw" | "swc1" => (false, 4, false),
            "sd" | "sdc1" => (false, 8, false),
            _ => return None,
        };
        let (location, _) = self.access(memory, bytes)?;
        let bits = self.bits_of(register)?;
        if load {
            let loaded = Value::read(location);
            let value = if signed {
                loaded.sign_extend(bits)
            } else {
                loaded.zero_extend(bits)
            };
            Some(Effect::transfers(self.write(register, value)?))
        } else {
            let value = self.read(register)?.truncate(bytes * 8);
            Some(Effect::transfers(vec![Transfer::new(location, value)]))
        }
    }

    /// `mult`, `multu`, `div`, `divu` and their `d` forms, into `hi` and `lo`.
    fn high_low(&self, mnemonic: &str, operands: &[Operand]) -> Option<Effect> {
        let [a, b] = operands else {
            return None;
        };
        let width: u16 = if mnemonic.starts_with('d') { 64 } else { 32 };
        let a = self.narrowed(a, width)?;
        let b = self.narrowed(b, width)?;
        let signed = !mnemonic.ends_with('u');
        let (hi, lo) = if mnemonic.trim_start_matches('d').starts_with("mult") {
            let wide = 2 * width;
            let extend = |v: Value| {
                if signed {
                    v.sign_extend(wide)
                } else {
                    v.zero_extend(wide)
                }
            };
            let product = Value::binary(BitOp::Multiply, extend(a), extend(b));
            let high = Value::binary(
                BitOp::LogicalShiftRight,
                product.clone(),
                Value::constant(i64::from(width), wide),
            );
            (high.truncate(width), product.truncate(width))
        } else {
            let (quotient, remainder) = if signed {
                (BitOp::SignedDivide, BitOp::SignedRemainder)
            } else {
                (BitOp::UnsignedDivide, BitOp::UnsignedRemainder)
            };
            (
                Value::binary(remainder, a.clone(), b.clone()),
                Value::binary(quotient, a, b),
            )
        };
        let mut transfers = self.write("hi", hi.sign_extend(self.bits))?;
        transfers.extend(self.write("lo", lo.sign_extend(self.bits))?);
        Some(Effect::transfers(transfers))
    }
}

impl IsaSemantics for Mips {
    fn word_bits(&self) -> u16 {
        self.bits
    }

    fn byte_order(&self) -> ByteOrder {
        self.order
    }

    fn register(&self, name: &str) -> Option<RegisterRef> {
        if let Some(n) = number(name) {
            return Some(RegisterRef::whole(format!("r{n}"), self.bits));
        }
        if matches!(name, "hi" | "lo") {
            return Some(RegisterRef::whole(name, self.bits));
        }
        let n: u8 = name.strip_prefix('f')?.parse().ok().filter(|n| *n < 32)?;
        Some(RegisterRef::whole(format!("f{n}"), 64))
    }

    fn is_zero(&self, name: &str) -> bool {
        number(name) == Some(0)
    }

    fn lift(&self, view: &InstructionView) -> Option<Effect> {
        let mnemonic = view.mnemonic.as_str();
        let operands = view.operands.as_slice();
        let word = self.bits;
        let arithmetic = |name: &str| -> Option<(BitOp, bool)> {
            let doubleword = name.starts_with('d') && name != "div" && name != "divu";
            let stem = if doubleword { &name[1..] } else { name };
            let op = match stem {
                "add" | "addu" | "addi" | "addiu" => BitOp::Add,
                "sub" | "subu" => BitOp::Subtract,
                "and" | "andi" => BitOp::And,
                "or" | "ori" => BitOp::Or,
                "xor" | "xori" => BitOp::Xor,
                "sll" | "sllv" => BitOp::ShiftLeft,
                "srl" | "srlv" => BitOp::LogicalShiftRight,
                "sra" | "srav" => BitOp::ArithmeticShiftRight,
                "mul" => BitOp::Multiply,
                _ => return None,
            };
            Some((op, doubleword))
        };
        if let Some((op, doubleword)) = arithmetic(mnemonic) {
            if matches!(mnemonic, "andi" | "ori" | "xori") {
                // The logical immediates zero-extend a 16-bit constant.
                let [d, s, Operand::Immediate(value)] = operands else {
                    return None;
                };
                let operands = [d.clone(), s.clone(), Operand::Immediate(value & 0xffff)];
                return self.operation(op, word == 64, &operands);
            }
            // The logical operations have no `d` form: they work on the whole register.
            let whole = matches!(op, BitOp::And | BitOp::Or | BitOp::Xor) && word == 64;
            return self.operation(op, doubleword || whole, operands);
        }
        match (mnemonic, operands) {
            ("nop" | "ssnop" | "sync", _) => Some(Effect::transfers(Vec::new())),
            ("nor", [Operand::Register(d), a, b]) => {
                let r = Value::complement(Value::or(self.value(a, word)?, self.value(b, word)?));
                Some(Effect::transfers(self.write(d, r)?))
            }
            ("dsll32" | "dsrl32" | "dsra32", [Operand::Register(d), s, Operand::Immediate(n)]) => {
                let op = match mnemonic {
                    "dsll32" => BitOp::ShiftLeft,
                    "dsrl32" => BitOp::LogicalShiftRight,
                    _ => BitOp::ArithmeticShiftRight,
                };
                let r = Value::binary(op, self.value(s, word)?, Value::constant(n + 32, word));
                Some(Effect::transfers(self.write(d, r)?))
            }
            (
                "movn" | "movz",
                [
                    Operand::Register(d),
                    Operand::Register(s),
                    Operand::Register(t),
                ],
            ) => {
                let zero = self.read(t)?.is_zero();
                let condition = if mnemonic == "movz" {
                    zero
                } else {
                    Value::equal(zero, Value::bit(false))
                };
                let r = Value::select(condition, self.read(s)?, self.read(d)?);
                Some(Effect::transfers(self.write(d, r)?))
            }
            (
                "ext" | "dext",
                [
                    Operand::Register(d),
                    Operand::Register(s),
                    Operand::Immediate(position),
                    Operand::Immediate(size),
                ],
            ) => {
                // Bits `position..position + size` of `s`, at the bottom of `d`.
                let width: u16 = if mnemonic == "ext" { 32 } else { 64 };
                let size = u16::try_from(*size)
                    .ok()
                    .filter(|s| *s >= 1 && *s <= width)?;
                let field = Value::binary(
                    BitOp::LogicalShiftRight,
                    self.read(s)?.truncate(width),
                    Value::constant(*position, width),
                )
                .truncate(size)
                .zero_extend(width);
                Some(Effect::transfers(self.write(d, field.sign_extend(word))?))
            }
            ("slt" | "slti", _) => self.set_if(Comparison::SignedLess, operands),
            ("sltu" | "sltiu", _) => self.set_if(Comparison::UnsignedLess, operands),
            ("lui", [Operand::Register(d), Operand::Immediate(value)]) => {
                let r = Value::constant(value << 16, 32).sign_extend(word);
                Some(Effect::transfers(self.write(d, r)?))
            }
            // `%hi(sym)`: the part of the address above what `%lo(sym)` adds,
            // already in place.
            ("lui", [Operand::Register(d), Operand::Relocation(node)]) => {
                Some(Effect::transfers(self.write(
                    d,
                    Value::Relocation {
                        node: *node,
                        bits: word,
                    },
                )?))
            }
            ("li", [Operand::Register(d), Operand::Immediate(value)]) => Some(Effect::transfers(
                self.write(d, Value::constant(*value, word))?,
            )),
            ("la" | "dla", [Operand::Register(d), Operand::Symbol(node, _)]) => {
                Some(Effect::transfers(self.write(
                    d,
                    Value::Symbol {
                        node: *node,
                        bits: word,
                    },
                )?))
            }
            ("move", [Operand::Register(d), Operand::Register(s)]) => {
                Some(Effect::transfers(self.write(d, self.read(s)?)?))
            }
            ("not", [Operand::Register(d), Operand::Register(s)]) => Some(Effect::transfers(
                self.write(d, Value::complement(self.read(s)?))?,
            )),
            ("neg" | "negu", [Operand::Register(d), Operand::Register(s)]) => Some(
                Effect::transfers(self.write(d, Value::negate(self.read(s)?))?),
            ),
            ("mult" | "multu" | "div" | "divu" | "dmult" | "dmultu" | "ddiv" | "ddivu", _) => {
                self.high_low(mnemonic, operands)
            }
            ("mfhi" | "mflo", [Operand::Register(d)]) => Some(Effect::transfers(
                self.write(d, self.read(&mnemonic[2..])?)?,
            )),
            ("mthi" | "mtlo", [Operand::Register(s)]) => Some(Effect::transfers(
                self.write(&mnemonic[2..], self.read(s)?)?,
            )),
            ("beq" | "beqz", _) => self.branch(Comparison::Equal, false, operands),
            ("bne" | "bnez", _) => self.branch(Comparison::NotEqual, false, operands),
            ("bltz", _) => self.branch(Comparison::SignedLess, false, operands),
            ("bgez", _) => self.branch(Comparison::SignedLessOrEqual, true, operands),
            ("blez", _) => self.branch(Comparison::SignedLessOrEqual, false, operands),
            ("bgtz", _) => self.branch(Comparison::SignedLess, true, operands),
            ("b" | "j", [target]) => Some(Self::delayed(Effect::control(
                ControlEffect::Jump(self.target(target)?),
                Vec::new(),
            ))),
            ("bal" | "jal", [target]) => self.call("ra", self.target(target)?),
            ("jr", [Operand::Register(register)]) => {
                let target = self.read(register)?;
                Some(Self::delayed(Effect::control(
                    if number(register) == Some(31) {
                        ControlEffect::Return(target)
                    } else {
                        ControlEffect::Jump(Target::Computed(target))
                    },
                    Vec::new(),
                )))
            }
            ("jalr", [Operand::Register(register)]) => {
                self.call("ra", Target::Computed(self.read(register)?))
            }
            ("jalr", [Operand::Register(link), Operand::Register(register)]) => {
                self.call(link, Target::Computed(self.read(register)?))
            }
            ("syscall", _) => Some(Effect::control(ControlEffect::SystemCall, Vec::new())),
            ("break", _) => Some(Effect::control(ControlEffect::Breakpoint, Vec::new())),
            _ => self.load_store(mnemonic, operands),
        }
    }
}
