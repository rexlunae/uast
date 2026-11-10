use super::flags;
use super::{
    BitOp, ControlEffect, Effect, Flag, InstructionView, IsaSemantics, Location, MemoryOperand,
    Operand, RegisterRef, Target, Transfer, UnaryBitOp, Value,
};
use uast_core::ByteOrder;

/// The lifting table for x86 and x86-64, in AT&T or Intel syntax.
pub(crate) struct X86 {
    /// 32 or 64.
    pub(crate) bits: u16,
    /// Whether operands are written source first (AT&T).
    pub(crate) att: bool,
}

/// The legacy general registers: 64-, 32-, 16- and 8-bit names, and the high byte.
const LEGACY: [(&str, &str, &str, &str, Option<&str>); 8] = [
    ("rax", "eax", "ax", "al", Some("ah")),
    ("rcx", "ecx", "cx", "cl", Some("ch")),
    ("rdx", "edx", "dx", "dl", Some("dh")),
    ("rbx", "ebx", "bx", "bl", Some("bh")),
    ("rsp", "esp", "sp", "spl", None),
    ("rbp", "ebp", "bp", "bpl", None),
    ("rsi", "esi", "si", "sil", None),
    ("rdi", "edi", "di", "dil", None),
];

/// The mnemonics the table knows, so an AT&T size suffix can be told from a mnemonic
/// that ends in the same letter.
const KNOWN: &[&str] = &[
    "mov", "movabs", "lea", "add", "sub", "and", "or", "xor", "cmp", "test", "inc", "dec", "neg",
    "not", "shl", "sal", "shr", "sar", "rol", "ror", "imul", "push", "pop", "leave", "ret", "call",
    "jmp", "nop", "xchg", "bswap", "movbe", "syscall", "sysenter", "int3", "int", "hlt", "ud2",
    "endbr64", "endbr32", "pause",
];

fn number(text: &str) -> Option<u8> {
    text.parse().ok()
}

impl X86 {
    fn stack(&self) -> &'static str {
        if self.bits == 64 { "rsp" } else { "esp" }
    }

    fn frame(&self) -> &'static str {
        if self.bits == 64 { "rbp" } else { "ebp" }
    }

    /// The mnemonic without an AT&T size suffix, and the size the suffix states in
    /// bytes. AT&T's extending moves (`movzbl`, `movslq`) become Intel's, with the
    /// source size.
    fn normalize(&self, mnemonic: &str) -> (String, Option<u16>) {
        if !self.att {
            return (mnemonic.to_string(), None);
        }
        let size = |c: char| match c {
            'b' => Some(1),
            'w' => Some(2),
            'l' => Some(4),
            'q' => Some(8),
            _ => None,
        };
        match mnemonic {
            "cltq" => return ("cdqe".into(), None),
            "cqto" => return ("cqo".into(), None),
            "cltd" => return ("cdq".into(), None),
            "cwtl" => return ("cwde".into(), None),
            _ => {}
        }
        for (prefix, intel) in [("movz", "movzx"), ("movs", "movsx")] {
            if let Some(rest) = mnemonic.strip_prefix(prefix)
                && rest.len() == 2
                && let (Some(from), Some(_)) = (
                    size(rest.chars().next().unwrap_or(' ')),
                    size(rest.chars().nth(1).unwrap_or(' ')),
                )
            {
                return (intel.into(), Some(from));
            }
        }
        // A conditional jump keeps its last letter (`jl`, `jb`); `jmpq` is `jmp` on
        // quads.
        if KNOWN.contains(&mnemonic)
            || (mnemonic.starts_with('j') && !mnemonic.starts_with("jmp"))
            || mnemonic.starts_with("set")
            || mnemonic
                .strip_prefix("cmov")
                .is_some_and(|code| flags::x86_condition(code).is_some())
        {
            return (mnemonic.to_string(), None);
        }
        if let Some(last) = mnemonic.chars().last()
            && let Some(bytes) = size(last)
        {
            let stem = &mnemonic[..mnemonic.len() - 1];
            // `cmovll` is `cmovl` on longs; `cmovl` alone is the condition `l`.
            let conditional = stem
                .strip_prefix("cmov")
                .is_some_and(|code| flags::x86_condition(code).is_some());
            if KNOWN.contains(&stem) || conditional {
                return (stem.to_string(), Some(bytes));
            }
        }
        (mnemonic.to_string(), None)
    }

    /// The width an instruction works at: its first register operand's, a memory
    /// operand's stated size, the AT&T suffix's, or the word.
    fn width(&self, operands: &[Operand], suffix: Option<u16>) -> u16 {
        if let Some(bits) = operands
            .iter()
            .find_map(|operand| operand.as_register().and_then(|r| self.bits_of(r)))
        {
            return bits;
        }
        if let Some(bytes) = operands.iter().find_map(|operand| match operand {
            Operand::Memory(memory) => memory.size,
            _ => None,
        }) {
            return bytes * 8;
        }
        suffix.map_or(self.bits, |bytes| bytes * 8)
    }

    fn store(&self, operand: &Operand, value: Value) -> Option<Vec<Transfer>> {
        match operand {
            Operand::Register(name) => self.write(name, value),
            Operand::Memory(memory) => {
                let bytes = value.bits() / 8;
                let (location, _) = self.access(memory, bytes)?;
                Some(vec![Transfer::new(location, value)])
            }
            _ => None,
        }
    }

    fn target(&self, operand: &Operand) -> Option<Target> {
        Some(match operand {
            Operand::Immediate(address) => {
                Target::Address(*address as u64 & (u64::MAX >> (64 - self.bits)))
            }
            Operand::Symbol(node, _) => Target::Symbol(*node),
            Operand::Register(name) | Operand::Indirect(name) => Target::Computed(self.read(name)?),
            Operand::Memory(_) => Target::Computed(self.value(operand, self.bits)?),
            _ => return None,
        })
    }

    /// `rsp -= word; [rsp] := value`.
    fn push(&self, value: Value) -> Option<Vec<Transfer>> {
        let word = self.bits;
        let sp = self.read(self.stack())?;
        let top = Value::subtract(sp, Value::constant(i64::from(word / 8), word));
        let mut transfers = self.write(self.stack(), top.clone())?;
        transfers.push(Transfer::new(
            Location::memory(top, word / 8, ByteOrder::Little),
            value.zero_extend(word),
        ));
        Some(transfers)
    }

    /// The word at the top of the stack, and `rsp += word + extra`.
    fn pop(&self, extra: i64) -> Option<(Value, Vec<Transfer>)> {
        let word = self.bits;
        let sp = self.read(self.stack())?;
        let top = Value::read(Location::memory(sp.clone(), word / 8, ByteOrder::Little));
        let next = Value::sum(sp, Value::constant(i64::from(word / 8) + extra, word));
        Some((top, self.write(self.stack(), next)?))
    }

    /// The arithmetic and logic instructions of two operands, `dst op= src`.
    fn arithmetic(&self, op: &str, operands: &[Operand], bits: u16) -> Option<Effect> {
        let [destination, source] = operands else {
            return None;
        };
        let a = self.value(destination, bits)?;
        let b = self.value(source, bits)?.sign_extend(bits);
        let same = destination.as_register().is_some()
            && destination.as_register() == source.as_register();
        let (result, flags, write) = match op {
            "add" => {
                let r = Value::sum(a.clone(), b.clone());
                (r.clone(), flags::add(&a, &b, &r), true)
            }
            "sub" | "cmp" => {
                let r = Value::subtract(a.clone(), b.clone());
                (r.clone(), flags::subtract(&a, &b, &r, true), op == "sub")
            }
            "and" | "test" => {
                let r = Value::and(a, b);
                (r.clone(), flags::logic(&r), op == "and")
            }
            "or" => {
                let r = Value::or(a, b);
                (r.clone(), flags::logic(&r), true)
            }
            "xor" => {
                // `xor eax, eax`: the idiom for zero.
                let r = if same {
                    Value::constant(0, bits)
                } else {
                    Value::xor(a, b)
                };
                (r.clone(), flags::logic(&r), true)
            }
            _ => return None,
        };
        let mut transfers = if write {
            self.store(destination, result)?
        } else {
            Vec::new()
        };
        transfers.extend(flags);
        Some(Effect::transfers(transfers))
    }

    fn shift(&self, op: &str, operands: &[Operand], bits: u16) -> Option<Effect> {
        let (destination, amount) = match operands {
            [destination] => (destination, Value::constant(1, bits)),
            [destination, amount] => (destination, self.value(amount, bits)?.zero_extend(bits)),
            _ => return None,
        };
        let mask = if bits == 64 { 63 } else { 31 };
        let amount = Value::and(amount, Value::constant(mask, bits));
        let a = self.value(destination, bits)?;
        let op = match op {
            "shl" | "sal" => BitOp::ShiftLeft,
            "shr" => BitOp::LogicalShiftRight,
            "sar" => BitOp::ArithmeticShiftRight,
            "ror" => BitOp::RotateRight,
            "rol" => {
                // A left rotation by n is a right rotation by width - n.
                let back = Value::subtract(Value::constant(i64::from(bits), bits), amount.clone());
                let r = Value::binary(BitOp::RotateRight, a, back);
                let mut transfers = self.store(destination, r)?;
                transfers.push(Transfer::new(
                    Location::Flag(Flag::Carry),
                    Value::Undefined { bits: 1 },
                ));
                transfers.push(Transfer::new(
                    Location::Flag(Flag::Overflow),
                    Value::Undefined { bits: 1 },
                ));
                return Some(Effect::transfers(transfers));
            }
            _ => return None,
        };
        let r = Value::binary(op, a, amount.clone());
        let mut transfers = self.store(destination, r.clone())?;
        // A shift by zero leaves the flags as they were.
        let unshifted = amount.is_zero();
        for transfer in flags::shift(&r) {
            let Location::Flag(flag) = transfer.destination else {
                continue;
            };
            let kept = Value::select(unshifted.clone(), Value::flag(flag), transfer.value);
            transfers.push(Transfer::new(Location::Flag(flag), kept));
        }
        Some(Effect::transfers(transfers))
    }

    fn undefined_flags() -> Vec<Transfer> {
        [Flag::Zero, Flag::Sign, Flag::Carry, Flag::Overflow]
            .into_iter()
            .map(|flag| Transfer::new(Location::Flag(flag), Value::Undefined { bits: 1 }))
            .collect()
    }
}

impl IsaSemantics for X86 {
    fn word_bits(&self) -> u16 {
        self.bits
    }

    fn byte_order(&self) -> ByteOrder {
        ByteOrder::Little
    }

    fn register(&self, name: &str) -> Option<RegisterRef> {
        let wide = self.bits == 64;
        for (quad, double, word, low, high) in LEGACY {
            let whole = if wide { quad } else { double };
            let slice = |offset, bits| Some(RegisterRef::slice(whole, offset, bits));
            match name {
                _ if name == quad && wide => return slice(0, 64),
                _ if name == double => return slice(0, 32),
                _ if name == word => return slice(0, 16),
                _ if name == low && (wide || high.is_some()) => return slice(0, 8),
                _ if Some(name) == high => return slice(8, 8),
                _ => {}
            }
        }
        if wide && let Some(rest) = name.strip_prefix('r') {
            let digits = rest.trim_end_matches(['d', 'w', 'b', 'l']);
            if let Some(n) = number(digits).filter(|n| (8..16).contains(n)) {
                let whole = format!("r{n}");
                return Some(match &rest[digits.len()..] {
                    "" => RegisterRef::whole(whole, 64),
                    "d" => RegisterRef::slice(whole, 0, 32),
                    "w" => RegisterRef::slice(whole, 0, 16),
                    "b" | "l" => RegisterRef::slice(whole, 0, 8),
                    _ => return None,
                });
            }
        }
        for (prefix, bits) in [("xmm", 128), ("ymm", 256), ("zmm", 512)] {
            if let Some(n) = name
                .strip_prefix(prefix)
                .and_then(number)
                .filter(|n| *n < 32)
            {
                return Some(RegisterRef::slice(format!("zmm{n}"), 0, bits));
            }
        }
        if let Some(n) = name.strip_prefix('k').and_then(number).filter(|n| *n < 8) {
            return Some(RegisterRef::whole(format!("k{n}"), 64));
        }
        if let Some(n) = name.strip_prefix("mm").and_then(number).filter(|n| *n < 8) {
            return Some(RegisterRef::whole(format!("mm{n}"), 64));
        }
        if ["cs", "ds", "es", "fs", "gs", "ss"].contains(&name) {
            return Some(RegisterRef::whole(name, 16));
        }
        None
    }

    fn program_counter(&self, name: &str) -> Option<Value> {
        matches!(name, "rip" | "eip").then_some(Value::NextAddress { bits: self.bits })
    }

    fn widened(&self, slice: &RegisterRef) -> Option<RegisterRef> {
        (self.bits == 64 && slice.bits == 32 && !slice.name.starts_with("zmm"))
            .then(|| RegisterRef::whole(slice.name.clone(), 64))
    }

    fn lift(&self, view: &InstructionView) -> Option<Effect> {
        let (mnemonic, suffix) = self.normalize(&view.mnemonic);
        let mut operands = view.operands.clone();
        if self.att {
            operands.reverse();
        }
        // Outside a branch, a bare symbol is the memory at it (`movl counter, %eax`);
        // `$counter` is its address.
        let branch =
            mnemonic.starts_with('j') || mnemonic.starts_with("loop") || mnemonic == "call";
        if !branch {
            for operand in &mut operands {
                if let Operand::Symbol(node, text) = operand
                    && !text.starts_with('$')
                {
                    *operand = Operand::Memory(MemoryOperand {
                        symbol: Some(*node),
                        ..MemoryOperand::default()
                    });
                }
            }
        }
        let bits = self.width(&operands, suffix);
        let word = self.bits;
        let mnemonic = mnemonic.as_str();
        match (mnemonic, operands.as_slice()) {
            ("nop" | "endbr64" | "endbr32" | "pause", _) => Some(Effect::transfers(Vec::new())),
            ("mov" | "movabs", [destination, source]) => {
                let value = self.value(source, bits)?;
                Some(Effect::transfers(self.store(destination, value)?))
            }
            ("movzx" | "movsx" | "movsxd", [destination, source]) => {
                let to = destination.as_register().and_then(|r| self.bits_of(r))?;
                let from = match source {
                    Operand::Register(name) => self.bits_of(name)?,
                    Operand::Memory(memory) => match memory.size.or(suffix) {
                        Some(bytes) => bytes * 8,
                        None if mnemonic == "movsxd" => 32,
                        None => return None,
                    },
                    _ => return None,
                };
                let value = self.value(source, from)?;
                let value = if mnemonic == "movzx" {
                    value.zero_extend(to)
                } else {
                    value.sign_extend(to)
                };
                Some(Effect::transfers(self.store(destination, value)?))
            }
            ("lea", [destination, Operand::Memory(memory)]) => {
                let (address, _) = self.address(memory)?;
                let bits = self.width(std::slice::from_ref(destination), None);
                Some(Effect::transfers(
                    self.store(destination, address.zero_extend(bits))?,
                ))
            }
            ("add" | "sub" | "cmp" | "and" | "or" | "xor" | "test", _) => {
                self.arithmetic(mnemonic, &operands, bits)
            }
            ("inc" | "dec", [destination]) => {
                let a = self.value(destination, bits)?;
                let one = Value::constant(1, bits);
                let (r, flags) = if mnemonic == "inc" {
                    let r = Value::sum(a.clone(), one.clone());
                    let flags = flags::add(&a, &one, &r);
                    (r, flags)
                } else {
                    let r = Value::subtract(a.clone(), one.clone());
                    let flags = flags::subtract(&a, &one, &r, true);
                    (r, flags)
                };
                let mut transfers = self.store(destination, r)?;
                // `inc` and `dec` leave the carry alone.
                transfers.extend(
                    flags
                        .into_iter()
                        .filter(|t| t.destination != Location::Flag(Flag::Carry)),
                );
                Some(Effect::transfers(transfers))
            }
            ("neg", [destination]) => {
                let a = self.value(destination, bits)?;
                let zero = Value::constant(0, bits);
                let r = Value::negate(a.clone());
                let mut transfers = self.store(destination, r.clone())?;
                transfers.extend(flags::subtract(&zero, &a, &r, true));
                Some(Effect::transfers(transfers))
            }
            ("not", [destination]) => {
                let r = Value::complement(self.value(destination, bits)?);
                Some(Effect::transfers(self.store(destination, r)?))
            }
            ("shl" | "sal" | "shr" | "sar" | "rol" | "ror", _) => {
                self.shift(mnemonic, &operands, bits)
            }
            ("imul", [destination, source]) => {
                let r = Value::binary(
                    BitOp::Multiply,
                    self.value(destination, bits)?,
                    self.value(source, bits)?,
                );
                let mut transfers = self.store(destination, r)?;
                transfers.extend(Self::undefined_flags());
                Some(Effect::transfers(transfers))
            }
            ("imul", [destination, source, factor]) => {
                let r = Value::binary(
                    BitOp::Multiply,
                    self.value(source, bits)?,
                    self.value(factor, bits)?,
                );
                let mut transfers = self.store(destination, r)?;
                transfers.extend(Self::undefined_flags());
                Some(Effect::transfers(transfers))
            }
            ("xchg", [left, right]) => {
                let a = self.value(left, bits)?;
                let b = self.value(right, bits)?;
                let mut transfers = self.store(left, b)?;
                transfers.extend(self.store(right, a)?);
                Some(Effect::transfers(transfers))
            }
            ("bswap", [destination]) => {
                let r = Value::unary(UnaryBitOp::ByteSwap, self.value(destination, bits)?);
                Some(Effect::transfers(self.store(destination, r)?))
            }
            ("movbe", [destination, source]) => {
                let r = Value::unary(UnaryBitOp::ByteSwap, self.value(source, bits)?);
                Some(Effect::transfers(self.store(destination, r)?))
            }
            ("cdqe" | "cwde" | "cbw", []) => {
                let (to, from) = match mnemonic {
                    "cdqe" => ("rax", "eax"),
                    "cwde" => ("eax", "ax"),
                    _ => ("ax", "al"),
                };
                let to_bits = self.bits_of(to)?;
                Some(Effect::transfers(
                    self.write(to, self.read(from)?.sign_extend(to_bits))?,
                ))
            }
            ("cqo" | "cdq" | "cwd", []) => {
                let (high, low) = match mnemonic {
                    "cqo" => ("rdx", "rax"),
                    "cdq" => ("edx", "eax"),
                    _ => ("dx", "ax"),
                };
                let bits = self.bits_of(low)?;
                let sign = Value::binary(
                    BitOp::ArithmeticShiftRight,
                    self.read(low)?,
                    Value::constant(i64::from(bits) - 1, bits),
                );
                Some(Effect::transfers(self.write(high, sign)?))
            }
            ("push", [source]) => {
                let value = self.value(source, word)?.sign_extend(word);
                Some(Effect::transfers(self.push(value)?))
            }
            ("pop", [destination]) => {
                let (top, mut transfers) = self.pop(0)?;
                transfers.extend(self.store(destination, top)?);
                Some(Effect::transfers(transfers))
            }
            ("leave", []) => {
                let frame = self.read(self.frame())?;
                let saved =
                    Value::read(Location::memory(frame.clone(), word / 8, ByteOrder::Little));
                let next = Value::sum(frame, Value::constant(i64::from(word / 8), word));
                let mut transfers = self.write(self.stack(), next)?;
                transfers.extend(self.write(self.frame(), saved)?);
                Some(Effect::transfers(transfers))
            }
            ("ret", []) | ("ret", [Operand::Immediate(_)]) => {
                let extra = match operands.as_slice() {
                    [Operand::Immediate(extra)] => *extra,
                    _ => 0,
                };
                let (address, transfers) = self.pop(extra)?;
                Some(Effect::control(ControlEffect::Return(address), transfers))
            }
            ("call", [target]) => {
                let target = self.target(target)?;
                let transfers = self.push(Value::NextAddress { bits: word })?;
                Some(Effect::control(ControlEffect::Call(target), transfers))
            }
            ("jmp", [target]) => Some(Effect::control(
                ControlEffect::Jump(self.target(target)?),
                Vec::new(),
            )),
            ("jcxz" | "jecxz" | "jrcxz", [target]) => {
                let counter = match mnemonic {
                    "jcxz" => "cx",
                    "jecxz" => "ecx",
                    _ => "rcx",
                };
                let guard = self.read(counter)?.is_zero();
                Some(
                    Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new())
                        .guarded(guard),
                )
            }
            (_, [target]) if mnemonic.starts_with('j') => {
                let guard = flags::x86_condition(&mnemonic[1..])?;
                Some(
                    Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new())
                        .guarded(guard),
                )
            }
            (_, [destination, source]) if mnemonic.starts_with("cmov") => {
                let condition = flags::x86_condition(&mnemonic[4..])?;
                let value = Value::select(
                    condition,
                    self.value(source, bits)?,
                    self.value(destination, bits)?,
                );
                Some(Effect::transfers(self.store(destination, value)?))
            }
            (_, [destination]) if mnemonic.starts_with("set") => {
                let condition = flags::x86_condition(&mnemonic[3..])?;
                Some(Effect::transfers(
                    self.store(destination, condition.zero_extend(8))?,
                ))
            }
            ("syscall" | "sysenter", []) => {
                Some(Effect::control(ControlEffect::SystemCall, Vec::new()))
            }
            ("int", [Operand::Immediate(_)]) => {
                Some(Effect::control(ControlEffect::SystemCall, Vec::new()))
            }
            ("int3", []) => Some(Effect::control(ControlEffect::Breakpoint, Vec::new())),
            ("hlt" | "ud2", []) => Some(Effect::control(ControlEffect::Halt, Vec::new())),
            _ => None,
        }
    }
}
