use super::flags;
use super::{
    ArmCondition, BitOp, ControlEffect, Effect, Flag, InstructionView, IsaSemantics, Location,
    Operand, RegisterRef, ShiftKind, Target, Transfer, UnaryBitOp, Value,
};
use uast_core::ByteOrder;

/// The lifting table for 32-bit Arm: A32, and T32 (Thumb and Thumb-2), in unified
/// syntax.
pub(crate) struct Arm {
    pub(crate) thumb: bool,
    pub(crate) order: ByteOrder,
}

/// The operations the table knows, and whether each takes an `s` suffix to set flags.
const BASES: &[(&str, bool)] = &[
    ("mov", true),
    ("movw", false),
    ("movt", false),
    ("mvn", true),
    ("add", true),
    ("sub", true),
    ("rsb", true),
    ("and", true),
    ("orr", true),
    ("eor", true),
    ("bic", true),
    ("lsl", true),
    ("lsr", true),
    ("asr", true),
    ("ror", true),
    ("mul", true),
    ("cmp", false),
    ("cmn", false),
    ("tst", false),
    ("teq", false),
    ("ldr", false),
    ("ldrb", false),
    ("ldrh", false),
    ("ldrsb", false),
    ("ldrsh", false),
    ("str", false),
    ("ldrd", false),
    ("strd", false),
    ("strb", false),
    ("strh", false),
    ("push", false),
    ("pop", false),
    ("ldm", false),
    ("ldmia", false),
    ("ldmfd", false),
    ("stmdb", false),
    ("stmfd", false),
    ("b", false),
    ("bl", false),
    ("blx", false),
    ("bx", false),
    ("cbz", false),
    ("cbnz", false),
    ("rev", false),
    ("svc", false),
    ("swi", false),
    ("bkpt", false),
    ("udf", false),
    ("nop", false),
];

/// A mnemonic split into its operation, whether it sets flags, and its condition.
struct Split<'a> {
    base: &'a str,
    sets_flags: bool,
    condition: Option<ArmCondition>,
}

/// Splits `mnemonic` into a known operation, an `s`, and a condition code, in UAL order
/// (`addseq`). `bls` is `b` on `ls`, not `bl` with an `s`, because `bl` takes no `s`.
fn split(mnemonic: &str) -> Option<Split<'_>> {
    BASES.iter().find_map(|&(base, takes_s)| {
        let rest = mnemonic.strip_prefix(base)?;
        let (sets_flags, rest) = match rest.strip_prefix('s') {
            Some(after)
                if takes_s && (after.is_empty() || ArmCondition::from_name(after).is_some()) =>
            {
                (true, after)
            }
            _ => (false, rest),
        };
        let condition = match rest {
            "" => None,
            code => Some(ArmCondition::from_name(code)?),
        };
        Some(Split {
            base,
            sets_flags,
            condition,
        })
    })
}

/// The number of a core register, for ordering a register list.
fn core_number(name: &str) -> Option<u8> {
    Some(match name {
        "sb" => 9,
        "sl" => 10,
        "fp" => 11,
        "ip" => 12,
        "sp" => 13,
        "lr" => 14,
        "pc" => 15,
        _ => name.strip_prefix('r')?.parse().ok().filter(|n| *n < 16)?,
    })
}

impl Arm {
    fn shifted(&self, operand: &Operand, shift: Option<&Operand>) -> Option<Value> {
        let value = self.value(operand, 32)?;
        let (kind, amount) = match shift {
            None => return Some(value),
            Some(Operand::Shift(kind, Some(amount))) => (kind, Value::constant(*amount, 32)),
            // A register amount is its bottom byte; 32 or more shifts everything out.
            Some(Operand::ShiftByRegister(kind, register)) => (
                kind,
                Value::and(self.read(register)?, Value::constant(0xff, 32)),
            ),
            Some(_) => return None,
        };
        let op = match kind {
            ShiftKind::ShiftLeft => BitOp::ShiftLeft,
            ShiftKind::LogicalShiftRight => BitOp::LogicalShiftRight,
            ShiftKind::ArithmeticShiftRight => BitOp::ArithmeticShiftRight,
            ShiftKind::RotateRight => BitOp::RotateRight,
            _ => return None,
        };
        Some(Value::binary(op, value, amount))
    }

    fn target(&self, operand: &Operand) -> Option<Target> {
        Some(match operand {
            Operand::Immediate(address) => Target::Address(*address as u64 & 0xffff_ffff),
            Operand::Symbol(node, _) => Target::Symbol(*node),
            Operand::Register(name) => Target::Computed(self.read(name)?),
            _ => return None,
        })
    }

    /// A write of `value` to `name`, or the control effect of writing it to `pc`.
    fn write_or_branch(
        &self,
        name: &str,
        value: Value,
        transfers: &mut Vec<Transfer>,
    ) -> Option<ControlEffect> {
        if core_number(name) == Some(15) {
            return Some(ControlEffect::Jump(Target::Computed(value)));
        }
        transfers.extend(self.write(name, value)?);
        Some(ControlEffect::FallThrough)
    }

    /// `ldm`/`pop` (`load`) or `stm`/`push` from `base`, with `writeback`. Loading `pc`
    /// returns.
    fn multiple(
        &self,
        base: &str,
        registers: &[String],
        load: bool,
        writeback: bool,
    ) -> Option<Effect> {
        let mut registers: Vec<(&String, u8)> = registers
            .iter()
            .map(|name| Some((name, core_number(name)?)))
            .collect::<Option<_>>()?;
        registers.sort_by_key(|(_, number)| *number);
        let count = registers.len() as i64;
        let at = self.read(base)?;
        let start = if load {
            at.clone()
        } else {
            Value::subtract(at.clone(), Value::constant(4 * count, 32))
        };
        let slot = |index: i64| {
            let address = if index == 0 {
                start.clone()
            } else {
                Value::sum(start.clone(), Value::constant(4 * index, 32))
            };
            Location::memory(address, 4, self.order)
        };
        let mut transfers = Vec::new();
        let mut control = ControlEffect::FallThrough;
        for (index, (name, number)) in registers.iter().enumerate() {
            let slot = slot(index as i64);
            if !load {
                transfers.push(Transfer::new(slot, self.read(name)?));
            } else if *number == 15 {
                control = ControlEffect::Return(Value::read(slot));
            } else {
                transfers.extend(self.write(name, Value::read(slot))?);
            }
        }
        if writeback {
            let moved = if load {
                Value::sum(at, Value::constant(4 * count, 32))
            } else {
                start
            };
            transfers.extend(self.write(base, moved)?);
        }
        Some(Effect::control(control, transfers))
    }

    fn load_store(&self, base: &str, operands: &[Operand]) -> Option<Effect> {
        let [Operand::Register(register), address @ ..] = operands else {
            return None;
        };
        let (bytes, signed) = match base {
            "ldr" | "str" => (4, false),
            "ldrb" | "strb" => (1, false),
            "ldrh" | "strh" => (2, false),
            "ldrsb" => (1, true),
            _ => (2, true),
        };
        let (location, mut transfers) = match address {
            // A T32 literal load reads at `pc` rounded down to a word.
            [Operand::Memory(memory)]
                if self.thumb && memory.base.as_deref().and_then(core_number) == Some(15) =>
            {
                let mut offset = memory.clone();
                offset.base = None;
                let (displacement, writeback) = self.address(&offset)?;
                let base = Value::and(self.read("pc")?, Value::constant(!3, 32));
                let location = Location::memory(Value::sum(base, displacement), bytes, self.order);
                (location, writeback)
            }
            [Operand::Memory(memory)] => self.access(memory, bytes)?,
            [Operand::Symbol(node, _)] => (
                Location::memory(
                    Value::Symbol {
                        node: *node,
                        bits: 32,
                    },
                    bytes,
                    self.order,
                ),
                Vec::new(),
            ),
            _ => return None,
        };
        if base.starts_with("ld") {
            let loaded = Value::read(location);
            let value = if signed {
                loaded.sign_extend(32)
            } else {
                loaded.zero_extend(32)
            };
            if core_number(register) == Some(15) {
                return Some(Effect::control(
                    ControlEffect::Jump(Target::Computed(value)),
                    transfers,
                ));
            }
            transfers.extend(self.write(register, value)?);
        } else {
            transfers.push(Transfer::new(
                location,
                self.read(register)?.truncate(bytes * 8),
            ));
        }
        Some(Effect::transfers(transfers))
    }

    fn data(&self, split: &Split<'_>, operands: &[Operand]) -> Option<Effect> {
        let base = split.base;
        let compare = matches!(base, "cmp" | "cmn" | "tst" | "teq");
        // `add r0, r1` is `add r0, r0, r1`; `cmp r0, r1` has no destination.
        let (destination, a, b, shift) = match operands {
            [
                Operand::Register(d),
                a @ Operand::Register(_),
                b,
                shift @ ..,
            ] if !compare
                && !matches!(b, Operand::Shift(..) | Operand::ShiftByRegister(..))
                && !matches!(base, "mov" | "mvn") =>
            {
                (Some(d.as_str()), self.value(a, 32)?, b, shift.first())
            }
            [Operand::Register(d), b, shift @ ..] if !compare => {
                (Some(d.as_str()), self.read(d)?, b, shift.first())
            }
            [a @ Operand::Register(_), b, shift @ ..] if compare => {
                (None, self.value(a, 32)?, b, shift.first())
            }
            _ => return None,
        };
        let b = self.shifted(b, shift)?;
        let (result, arithmetic) = match base {
            "mov" => (b.clone(), None),
            "mvn" => (Value::complement(b.clone()), None),
            "add" | "cmn" => (Value::sum(a.clone(), b.clone()), Some(true)),
            "sub" | "cmp" => (Value::subtract(a.clone(), b.clone()), Some(false)),
            "rsb" => (Value::subtract(b.clone(), a.clone()), Some(false)),
            "and" | "tst" => (Value::and(a.clone(), b.clone()), None),
            "orr" => (Value::or(a.clone(), b.clone()), None),
            "eor" | "teq" => (Value::xor(a.clone(), b.clone()), None),
            "bic" => (Value::and(a.clone(), Value::complement(b.clone())), None),
            "lsl" | "lsr" | "asr" | "ror" => {
                let op = match base {
                    "lsl" => BitOp::ShiftLeft,
                    "lsr" => BitOp::LogicalShiftRight,
                    "asr" => BitOp::ArithmeticShiftRight,
                    _ => BitOp::RotateRight,
                };
                (Value::binary(op, a.clone(), b.clone()), None)
            }
            "mul" => (Value::binary(BitOp::Multiply, a.clone(), b.clone()), None),
            _ => return None,
        };
        let mut transfers = Vec::new();
        let mut control = ControlEffect::FallThrough;
        if let Some(destination) = destination {
            control = if base == "mov"
                && destination == "pc"
                && matches!(operands.get(1), Some(Operand::Register(r)) if r == "lr")
            {
                ControlEffect::Return(result.clone())
            } else {
                self.write_or_branch(destination, result.clone(), &mut transfers)?
            };
        }
        if split.sets_flags || compare {
            transfers.extend(match (base, arithmetic) {
                (_, Some(true)) => flags::add(&a, &b, &result),
                ("rsb", Some(false)) => flags::subtract(&b, &a, &result, false),
                (_, Some(false)) => flags::subtract(&a, &b, &result, false),
                // A logical operation sets N and Z, and C from a shift, which is
                // not modelled.
                _ => {
                    let mut set = flags::logic(&result);
                    set.retain(|t| {
                        matches!(t.destination, Location::Flag(Flag::Zero | Flag::Sign))
                    });
                    if shift.is_some() || matches!(base, "lsl" | "lsr" | "asr" | "ror") {
                        set.push(Transfer::new(
                            Location::Flag(Flag::Carry),
                            Value::Undefined { bits: 1 },
                        ));
                    }
                    set
                }
            });
        }
        Some(Effect::control(control, transfers))
    }

    fn unguarded(&self, split: &Split<'_>, operands: &[Operand]) -> Option<Effect> {
        let link = || self.write("lr", Value::NextAddress { bits: 32 });
        match (split.base, operands) {
            ("nop", []) => Some(Effect::transfers(Vec::new())),
            // The low half of a register, the high half cleared (`:lower16:sym`).
            (
                "movw",
                [
                    Operand::Register(d),
                    low @ (Operand::Immediate(_) | Operand::Relocation(_)),
                ],
            ) => {
                let low = self.value(low, 32)?;
                let low = Value::and(low, Value::constant(0xffff, 32));
                Some(Effect::transfers(self.write(d, low)?))
            }
            // The high half of a register, the low half kept (`:upper16:sym`).
            (
                "movt",
                [
                    Operand::Register(d),
                    high @ (Operand::Immediate(_) | Operand::Relocation(_)),
                ],
            ) => {
                let high = Value::and(self.value(high, 32)?, Value::constant(0xffff, 32));
                let kept = Value::and(self.read(d)?, Value::constant(0xffff, 32));
                let placed = Value::binary(BitOp::ShiftLeft, high, Value::constant(16, 32));
                Some(Effect::transfers(
                    self.write(d, Value::binary(BitOp::Or, kept, placed))?,
                ))
            }
            ("b", [target]) => Some(Effect::control(
                ControlEffect::Jump(self.target(target)?),
                Vec::new(),
            )),
            ("bl" | "blx", [target]) => Some(Effect::control(
                ControlEffect::Call(self.target(target)?),
                link()?,
            )),
            ("bx", [Operand::Register(register)]) => {
                let target = self.read(register)?;
                Some(Effect::control(
                    if core_number(register) == Some(14) {
                        ControlEffect::Return(target)
                    } else {
                        ControlEffect::Jump(Target::Computed(target))
                    },
                    Vec::new(),
                ))
            }
            ("cbz" | "cbnz", [Operand::Register(register), target]) => {
                let zero = self.read(register)?.is_zero();
                let guard = if split.base == "cbz" {
                    zero
                } else {
                    Value::equal(zero, Value::bit(false))
                };
                Some(
                    Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new())
                        .guarded(guard),
                )
            }
            ("push", [Operand::Registers(list)]) => self.multiple("sp", list, false, true),
            ("push", [Operand::Register(one)]) => {
                self.multiple("sp", std::slice::from_ref(one), false, true)
            }
            ("pop", [Operand::Registers(list)]) => self.multiple("sp", list, true, true),
            ("pop", [Operand::Register(one)]) => {
                self.multiple("sp", std::slice::from_ref(one), true, true)
            }
            ("ldm" | "ldmia" | "ldmfd" | "stmdb" | "stmfd", [base, list]) => {
                let (base, writeback) = match base {
                    Operand::Register(name) => (name.clone(), false),
                    Operand::Symbol(_, text) => (text.strip_suffix('!')?.to_string(), true),
                    _ => return None,
                };
                let list = match list {
                    Operand::Registers(list) => list.clone(),
                    Operand::Register(one) => vec![one.clone()],
                    _ => return None,
                };
                self.multiple(&base, &list, split.base.starts_with("ld"), writeback)
            }
            ("ldr" | "ldrb" | "ldrh" | "ldrsb" | "ldrsh" | "str" | "strb" | "strh", _) => {
                self.load_store(split.base, operands)
            }
            // Two words at consecutive addresses, all at once.
            (
                "ldrd" | "strd",
                [
                    Operand::Register(first),
                    Operand::Register(second),
                    Operand::Memory(memory),
                ],
            ) if !memory.writeback && !memory.post_index => {
                let (address, _) = self.address(memory)?;
                let low = Location::memory(address.clone(), 4, self.order);
                let high =
                    Location::memory(Value::sum(address, Value::constant(4, 32)), 4, self.order);
                let mut transfers = Vec::new();
                if split.base == "ldrd" {
                    transfers.extend(self.write(first, Value::read(low))?);
                    transfers.extend(self.write(second, Value::read(high))?);
                } else {
                    transfers.push(Transfer {
                        destination: low,
                        value: self.read(first)?,
                    });
                    transfers.push(Transfer {
                        destination: high,
                        value: self.read(second)?,
                    });
                }
                Some(Effect::transfers(transfers))
            }
            ("rev", [Operand::Register(d), Operand::Register(n)]) => Some(Effect::transfers(
                self.write(d, Value::unary(UnaryBitOp::ByteSwap, self.read(n)?))?,
            )),
            ("svc" | "swi", [_]) => Some(Effect::control(ControlEffect::SystemCall, Vec::new())),
            ("bkpt", _) => Some(Effect::control(ControlEffect::Breakpoint, Vec::new())),
            ("udf", _) => Some(Effect::control(ControlEffect::Halt, Vec::new())),
            _ => self.data(split, operands),
        }
    }
}

impl IsaSemantics for Arm {
    fn word_bits(&self) -> u16 {
        32
    }

    fn byte_order(&self) -> ByteOrder {
        self.order
    }

    fn register(&self, name: &str) -> Option<RegisterRef> {
        if let Some(number) = core_number(name) {
            return Some(RegisterRef::whole(format!("r{number}"), 32));
        }
        let (prefix, rest) = name.split_at(1.min(name.len()));
        let n: u16 = rest.parse().ok()?;
        Some(match prefix {
            "q" if n < 16 => RegisterRef::whole(format!("q{n}"), 128),
            "d" if n < 32 => RegisterRef::slice(format!("q{}", n / 2), (n % 2) * 64, 64),
            "s" if n < 32 => RegisterRef::slice(format!("q{}", n / 4), (n % 4) * 32, 32),
            _ => return None,
        })
    }

    fn program_counter(&self, name: &str) -> Option<Value> {
        // Reading `pc` gives the instruction's address plus 8 in A32 and plus 4 in T32.
        (core_number(name) == Some(15)).then(|| {
            Value::sum(
                Value::InstructionAddress { bits: 32 },
                Value::constant(if self.thumb { 4 } else { 8 }, 32),
            )
        })
    }

    fn lift(&self, view: &InstructionView) -> Option<Effect> {
        let mnemonic = view.mnemonic.as_str();
        if mnemonic.starts_with("it") && mnemonic[2..].chars().all(|c| c == 't' || c == 'e') {
            // An IT block's conditions are repeated on the instructions it governs.
            return Some(Effect::transfers(Vec::new()));
        }
        let split = split(mnemonic)?;
        let effect = self.unguarded(&split, &view.operands)?;
        match split.condition {
            None | Some(ArmCondition::Always) => Some(effect),
            Some(condition) => Some(effect.guarded(condition.test())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split;
    use crate::machine::ArmCondition;

    #[test]
    fn mnemonics_split_into_operation_flags_and_condition() {
        fn parts(m: &str) -> Option<(&str, bool, Option<ArmCondition>)> {
            split(m).map(|s| (s.base, s.sets_flags, s.condition))
        }
        use ArmCondition::{Equal, Less, LowerOrSame, NotEqual};
        assert_eq!(parts("addseq"), Some(("add", true, Some(Equal))));
        assert_eq!(parts("bls"), Some(("b", false, Some(LowerOrSame))));
        assert_eq!(parts("blt"), Some(("b", false, Some(Less))));
        assert_eq!(parts("bleq"), Some(("bl", false, Some(Equal))));
        assert_eq!(parts("movs"), Some(("mov", true, None)));
        assert_eq!(parts("teq"), Some(("teq", false, None)));
        assert_eq!(parts("bxne"), Some(("bx", false, Some(NotEqual))));
        assert_eq!(parts("addhs"), parts("addcs"));
        assert_eq!(parts("vadd"), None);
    }
}
