use super::{
    BitOp, Comparison, ControlEffect, Effect, InstructionView, IsaSemantics, Operand, RegisterRef,
    Target, Transfer, UnaryBitOp, Value,
};
use uast_core::ByteOrder;

/// The lifting table for RISC-V (RV32 and RV64, with M, the compressed forms and the
/// standard pseudo-instructions).
pub(crate) struct RiscV {
    /// XLEN: 32 or 64.
    pub(crate) bits: u16,
    pub(crate) order: ByteOrder,
}

/// The integer registers' ABI names, by number.
const ABI: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];

/// The floating-point registers' ABI names, by number.
const FLOAT_ABI: [&str; 32] = [
    "ft0", "ft1", "ft2", "ft3", "ft4", "ft5", "ft6", "ft7", "fs0", "fs1", "fa0", "fa1", "fa2",
    "fa3", "fa4", "fa5", "fa6", "fa7", "fs2", "fs3", "fs4", "fs5", "fs6", "fs7", "fs8", "fs9",
    "fs10", "fs11", "ft8", "ft9", "ft10", "ft11",
];

fn integer_number(name: &str) -> Option<usize> {
    if name == "fp" {
        return Some(8);
    }
    ABI.iter().position(|abi| *abi == name).or_else(|| {
        name.strip_prefix('x')
            .and_then(|n| n.parse().ok())
            .filter(|n| *n < 32)
    })
}

impl RiscV {
    fn target(&self, operand: &Operand) -> Option<Target> {
        Some(match operand {
            Operand::Immediate(address) => {
                Target::Address(*address as u64 & (u64::MAX >> (64 - self.bits)))
            }
            Operand::Symbol(node, _) => Target::Symbol(*node),
            _ => return None,
        })
    }

    fn link(&self, register: &str) -> Option<Vec<Transfer>> {
        self.write(register, Value::NextAddress { bits: self.bits })
    }

    /// A jump that links into `link` (none for `zero`): a call, or a plain jump.
    fn jump(&self, link: &str, target: Target) -> Option<Effect> {
        if self.is_zero(link) {
            return Some(Effect::control(ControlEffect::Jump(target), Vec::new()));
        }
        Some(Effect::control(
            ControlEffect::Call(target),
            self.link(link)?,
        ))
    }

    /// `jalr`'s target: a register plus an offset, written `jalr rd, rs, imm` or
    /// `jalr rd, imm(rs)`.
    fn register_target(&self, operands: &[Operand]) -> Option<(String, Value)> {
        let (base, target) = self.register_sum(operands)?;
        Some((base, self.aligned(target)))
    }

    /// A `jalr` target with bit zero cleared, as the instruction clears it.
    fn aligned(&self, target: Value) -> Value {
        Value::and(target, Value::constant(!1, self.bits))
    }

    /// The register and register-plus-offset sum `jalr` names.
    fn register_sum(&self, operands: &[Operand]) -> Option<(String, Value)> {
        let word = self.bits;
        match operands {
            [Operand::Register(base)] => Some((base.clone(), self.read(base)?)),
            [Operand::Register(base), Operand::Immediate(offset)] => Some((
                base.clone(),
                Value::sum(self.read(base)?, Value::constant(*offset, word)),
            )),
            [Operand::Memory(memory)] => {
                let (address, _) = self.address(memory)?;
                let base = memory.base.clone()?;
                let address = if memory.displacement == 0 {
                    self.read(&base)?
                } else {
                    address
                };
                Some((base, address))
            }
            _ => None,
        }
    }

    /// An `rd := op(rs1, rs2)` operation, at 32 bits and sign-extended for the `w`
    /// forms.
    fn operation(&self, op: BitOp, word: bool, operands: &[Operand]) -> Option<Effect> {
        let (d, a, b) = match operands {
            [Operand::Register(d), a, b] => (d, a, b),
            // The compressed two-address form, `c.add a0, a1`.
            [Operand::Register(d), b] => (d, &operands[0], b),
            _ => return None,
        };
        let width = if word { 32 } else { self.bits };
        let a = self.narrowed(a, width)?;
        let mut b = self.narrowed(b, width)?;
        if matches!(
            op,
            BitOp::ShiftLeft | BitOp::LogicalShiftRight | BitOp::ArithmeticShiftRight
        ) {
            b = Value::and(b, Value::constant(i64::from(width) - 1, width));
        }
        let r = Value::binary(op, a, b).sign_extend(self.bits);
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
        let a = self.value(a, self.bits)?;
        let b = self.value(b, self.bits)?;
        let r = Value::compare(comparison, a, b).zero_extend(self.bits);
        Some(Effect::transfers(self.write(d, r)?))
    }

    fn branch(&self, comparison: Comparison, swap: bool, operands: &[Operand]) -> Option<Effect> {
        let (a, b, target) = match operands {
            [a, b, target] => (self.value(a, self.bits)?, self.value(b, self.bits)?, target),
            // The `z` forms compare with zero.
            [a, target] => (
                self.value(a, self.bits)?,
                Value::constant(0, self.bits),
                target,
            ),
            _ => return None,
        };
        let (a, b) = if swap { (b, a) } else { (a, b) };
        Some(
            Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new())
                .guarded(Value::compare(comparison, a, b)),
        )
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
            "flw" => (true, 4, false),
            "fld" => (true, 8, false),
            "sb" => (false, 1, false),
            "sh" => (false, 2, false),
            "sw" | "fsw" => (false, 4, false),
            "sd" | "fsd" => (false, 8, false),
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
}

impl IsaSemantics for RiscV {
    fn word_bits(&self) -> u16 {
        self.bits
    }

    fn byte_order(&self) -> ByteOrder {
        self.order
    }

    fn register(&self, name: &str) -> Option<RegisterRef> {
        if let Some(n) = integer_number(name) {
            return Some(RegisterRef::whole(format!("x{n}"), self.bits));
        }
        let n = FLOAT_ABI.iter().position(|abi| *abi == name).or_else(|| {
            name.strip_prefix('f')
                .and_then(|n| n.parse().ok())
                .filter(|n: &usize| *n < 32)
        })?;
        Some(RegisterRef::whole(format!("f{n}"), 64))
    }

    fn is_zero(&self, name: &str) -> bool {
        integer_number(name) == Some(0)
    }

    fn lift(&self, view: &InstructionView) -> Option<Effect> {
        let mnemonic = view.mnemonic.strip_prefix("c.").unwrap_or(&view.mnemonic);
        let operands = view.operands.as_slice();
        let word = self.bits;
        let shift_op = |name: &str| match name {
            "sll" | "slli" | "sllw" | "slliw" => Some(BitOp::ShiftLeft),
            "srl" | "srli" | "srlw" | "srliw" => Some(BitOp::LogicalShiftRight),
            "sra" | "srai" | "sraw" | "sraiw" => Some(BitOp::ArithmeticShiftRight),
            _ => None,
        };
        let op = match mnemonic.trim_end_matches('w').trim_end_matches('i') {
            "add" | "addi" => Some(BitOp::Add),
            "sub" => Some(BitOp::Subtract),
            "and" => Some(BitOp::And),
            "or" => Some(BitOp::Or),
            "xor" => Some(BitOp::Xor),
            "mul" => Some(BitOp::Multiply),
            "div" => Some(BitOp::SignedDivide),
            "divu" => Some(BitOp::UnsignedDivide),
            "rem" => Some(BitOp::SignedRemainder),
            "remu" => Some(BitOp::UnsignedRemainder),
            _ => shift_op(mnemonic),
        };
        if let Some(op) = op {
            let w = self.bits == 64 && mnemonic.ends_with('w');
            return self.operation(op, w, operands);
        }
        match (mnemonic, operands) {
            ("nop" | "fence" | "fence.i", _) => Some(Effect::transfers(Vec::new())),
            ("addi16sp", [Operand::Register(sp), Operand::Immediate(value)]) => {
                let r = Value::sum(self.read(sp)?, Value::constant(*value, word));
                Some(Effect::transfers(self.write(sp, r)?))
            }
            (
                "addi4spn",
                [
                    Operand::Register(d),
                    Operand::Register(sp),
                    Operand::Immediate(value),
                ],
            ) => {
                let r = Value::sum(self.read(sp)?, Value::constant(*value, word));
                Some(Effect::transfers(self.write(d, r)?))
            }
            ("slt" | "slti", _) => self.set_if(Comparison::SignedLess, operands),
            ("sltu" | "sltiu", _) => self.set_if(Comparison::UnsignedLess, operands),
            ("seqz" | "snez" | "sltz" | "sgtz", [Operand::Register(d), source]) => {
                let a = self.value(source, word)?;
                let zero = Value::constant(0, word);
                let r = match mnemonic {
                    "seqz" => Value::equal(a, zero),
                    "snez" => Value::not_equal(a, zero),
                    "sltz" => Value::compare(Comparison::SignedLess, a, zero),
                    _ => Value::compare(Comparison::SignedLess, zero, a),
                };
                Some(Effect::transfers(self.write(d, r.zero_extend(word))?))
            }
            ("lui", [Operand::Register(d), Operand::Immediate(value)]) => {
                let r = Value::constant(value << 12, 32).sign_extend(word);
                Some(Effect::transfers(self.write(d, r)?))
            }
            ("auipc", [Operand::Register(d), Operand::Immediate(value)]) => {
                let offset = Value::constant(value << 12, 32).sign_extend(word);
                let r = Value::sum(Value::InstructionAddress { bits: word }, offset);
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
            ("auipc", [Operand::Register(d), high @ Operand::Relocation(_)]) => {
                let high = self.value(high, 32)?;
                let offset = Value::binary(BitOp::ShiftLeft, high, Value::constant(12, 32))
                    .sign_extend(word);
                let r = Value::sum(Value::InstructionAddress { bits: word }, offset);
                Some(Effect::transfers(self.write(d, r)?))
            }
            ("li", [Operand::Register(d), Operand::Immediate(value)]) => Some(Effect::transfers(
                self.write(d, Value::constant(*value, word))?,
            )),
            ("mv", [Operand::Register(d), Operand::Register(s)]) => {
                Some(Effect::transfers(self.write(d, self.read(s)?)?))
            }
            ("not", [Operand::Register(d), Operand::Register(s)]) => Some(Effect::transfers(
                self.write(d, Value::complement(self.read(s)?))?,
            )),
            ("neg", [Operand::Register(d), Operand::Register(s)]) => Some(Effect::transfers(
                self.write(d, Value::negate(self.read(s)?))?,
            )),
            ("negw", [Operand::Register(d), Operand::Register(s)]) => {
                Some(Effect::transfers(self.write(
                    d,
                    Value::negate(self.read(s)?.truncate(32)).sign_extend(word),
                )?))
            }
            ("sext.w", [Operand::Register(d), Operand::Register(s)]) => Some(Effect::transfers(
                self.write(d, self.read(s)?.truncate(32).sign_extend(word))?,
            )),
            ("rev8", [Operand::Register(d), Operand::Register(s)]) => Some(Effect::transfers(
                self.write(d, Value::unary(UnaryBitOp::ByteSwap, self.read(s)?))?,
            )),
            ("la" | "lla", [Operand::Register(d), Operand::Symbol(node, _)]) => {
                Some(Effect::transfers(self.write(
                    d,
                    Value::Symbol {
                        node: *node,
                        bits: word,
                    },
                )?))
            }
            ("beq" | "beqz", _) => self.branch(Comparison::Equal, false, operands),
            ("bne" | "bnez", _) => self.branch(Comparison::NotEqual, false, operands),
            ("blt" | "bltz", _) => self.branch(Comparison::SignedLess, false, operands),
            ("bge" | "bgez", _) => self.branch(Comparison::SignedLessOrEqual, true, operands),
            ("bltu", _) => self.branch(Comparison::UnsignedLess, false, operands),
            ("bgeu", _) => self.branch(Comparison::UnsignedLessOrEqual, true, operands),
            ("bgt" | "bgtz", _) => self.branch(Comparison::SignedLess, true, operands),
            ("ble" | "blez", _) => self.branch(Comparison::SignedLessOrEqual, false, operands),
            ("bgtu", _) => self.branch(Comparison::UnsignedLess, true, operands),
            ("bleu", _) => self.branch(Comparison::UnsignedLessOrEqual, false, operands),
            ("j" | "tail", [target]) => Some(Effect::control(
                ControlEffect::Jump(self.target(target)?),
                Vec::new(),
            )),
            ("jal" | "call", [target]) => self.jump("ra", self.target(target)?),
            ("jal", [Operand::Register(link), target]) => self.jump(link, self.target(target)?),
            ("ret", []) => Some(Effect::control(
                ControlEffect::Return(self.aligned(self.read("ra")?)),
                Vec::new(),
            )),
            ("jr", rest) => {
                let (base, target) = self.register_target(rest)?;
                Some(Effect::control(
                    if integer_number(&base) == Some(1) {
                        ControlEffect::Return(target)
                    } else {
                        ControlEffect::Jump(Target::Computed(target))
                    },
                    Vec::new(),
                ))
            }
            ("jalr", [Operand::Register(only)]) => {
                self.jump("ra", Target::Computed(self.aligned(self.read(only)?)))
            }
            ("jalr", [Operand::Register(link), rest @ ..]) => {
                let (base, target) = self.register_target(rest)?;
                if self.is_zero(link) && integer_number(&base) == Some(1) {
                    return Some(Effect::control(ControlEffect::Return(target), Vec::new()));
                }
                self.jump(link, Target::Computed(target))
            }
            ("ecall", []) => Some(Effect::control(ControlEffect::SystemCall, Vec::new())),
            ("ebreak", []) => Some(Effect::control(ControlEffect::Breakpoint, Vec::new())),
            ("unimp", []) => Some(Effect::control(ControlEffect::Halt, Vec::new())),
            _ => self.load_store(mnemonic, operands),
        }
    }
}
