use super::flags;
use super::{
    BitOp, Comparison, ControlEffect, Effect, Flag, InstructionView, IsaSemantics, Location,
    MemoryOperand, Operand, RegisterRef, Target, Transfer, UnaryBitOp, Value, X86Condition,
};
use uast_core::ByteOrder;

mod arithmetic;
mod carry_op;
mod double_shift;
mod shift;
mod sse;

use arithmetic::Arithmetic;
use carry_op::CarryOp;
use double_shift::DoubleShift;
use shift::Shift;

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
    "endbr64", "endbr32", "pause", "adc", "sbb", "mul", "mulx", "adcx", "adox", "rorx", "shrd",
    "shld", "andn", "bzhi", "shlx", "shrx", "sarx", "bt", "clc", "stc", "cmc",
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
            || sse::KNOWN.contains(&mnemonic)
            || (mnemonic.starts_with('j') && !mnemonic.starts_with("jmp"))
            || mnemonic.starts_with("set")
            || mnemonic
                .strip_prefix("cmov")
                .is_some_and(|code| X86Condition::from_name(code).is_some())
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
                .is_some_and(|code| X86Condition::from_name(code).is_some());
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
    fn arithmetic(&self, op: Arithmetic, operands: &[Operand], bits: u16) -> Option<Effect> {
        let [destination, source] = operands else {
            return None;
        };
        let a = self.value(destination, bits)?;
        let b = self.value(source, bits)?.sign_extend(bits);
        let same = destination.as_register().is_some()
            && destination.as_register() == source.as_register();
        let (result, flags) = match op {
            Arithmetic::Add => {
                let r = Value::sum(a.clone(), b.clone());
                (r.clone(), flags::add(&a, &b, &r))
            }
            Arithmetic::Subtract | Arithmetic::Compare => {
                let r = Value::subtract(a.clone(), b.clone());
                (r.clone(), flags::subtract(&a, &b, &r, true))
            }
            Arithmetic::And | Arithmetic::Test => {
                let r = Value::and(a, b);
                (r.clone(), flags::logic(&r))
            }
            Arithmetic::Or => {
                let r = Value::or(a, b);
                (r.clone(), flags::logic(&r))
            }
            Arithmetic::Xor => {
                // `xor eax, eax`: the idiom for zero.
                let r = if same {
                    Value::constant(0, bits)
                } else {
                    Value::xor(a, b)
                };
                (r.clone(), flags::logic(&r))
            }
        };
        let mut transfers = if op.writes() {
            self.store(destination, result)?
        } else {
            Vec::new()
        };
        transfers.extend(flags);
        Some(Effect::transfers(transfers))
    }

    fn shift(&self, op: Shift, operands: &[Operand], bits: u16) -> Option<Effect> {
        let (destination, amount) = match operands {
            [destination] => (destination, Value::constant(1, bits)),
            [destination, amount] => (destination, self.value(amount, bits)?.zero_extend(bits)),
            _ => return None,
        };
        let mask = if bits == 64 { 63 } else { 31 };
        let amount = Value::and(amount, Value::constant(mask, bits));
        let a = self.value(destination, bits)?;
        let op = match op {
            Shift::Left => BitOp::ShiftLeft,
            Shift::LogicalRight => BitOp::LogicalShiftRight,
            Shift::ArithmeticRight => BitOp::ArithmeticShiftRight,
            Shift::RotateRight => BitOp::RotateRight,
            Shift::RotateLeft => {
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

    /// `adc` and `sbb`: `dst op= src` with the carry flag carried in.
    fn with_carry(&self, op: CarryOp, operands: &[Operand], bits: u16) -> Option<Effect> {
        let [destination, source] = operands else {
            return None;
        };
        let a = self.value(destination, bits)?;
        let b = self.value(source, bits)?.sign_extend(bits);
        let carry = Value::flag(Flag::Carry);
        let carried = carry.clone().zero_extend(bits);
        let (result, flags) = match op {
            CarryOp::AddWithCarry => {
                let r = Value::sum(Value::sum(a.clone(), b.clone()), carried);
                (r.clone(), flags::add_with_carry(&a, &b, &carry, &r))
            }
            CarryOp::SubtractWithBorrow => {
                let r = Value::subtract(Value::subtract(a.clone(), b.clone()), carried);
                (r.clone(), flags::subtract_with_borrow(&a, &b, &carry, &r))
            }
        };
        let mut transfers = self.store(destination, result)?;
        transfers.extend(flags);
        Some(Effect::transfers(transfers))
    }

    /// `adcx` and `adox`: `dst += src + flag`, where the one flag (carry for `adcx`,
    /// overflow for `adox`) is both the carry in and the only flag written.
    fn add_one_flag(&self, flag: Flag, operands: &[Operand], bits: u16) -> Option<Effect> {
        let [destination, source] = operands else {
            return None;
        };
        let a = self.value(destination, bits)?;
        let b = self.value(source, bits)?;
        let carry = Value::flag(flag);
        let r = Value::sum(Value::sum(a.clone(), b), carry.clone().zero_extend(bits));
        let mut transfers = self.store(destination, r.clone())?;
        transfers.push(Transfer::new(
            Location::Flag(flag),
            flags::carry_out(&a, &carry, &r),
        ));
        Some(Effect::transfers(transfers))
    }

    /// The full product of `a` and `b`, each `bits` wide, as its low and high halves.
    fn widening_product(a: Value, b: Value, bits: u16, signed: bool) -> (Value, Value) {
        let wide = bits * 2;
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
            Value::constant(i64::from(bits), wide),
        )
        .truncate(bits);
        (product.truncate(bits), high)
    }

    /// One-operand `mul` and `imul`: the accumulator times `source`, the product's low
    /// half in the accumulator and its high half in `dx` (`ah` for bytes). Carry and
    /// overflow say whether the high half is needed.
    fn widening_multiply(&self, source: &Operand, bits: u16, signed: bool) -> Option<Effect> {
        let (low, high) = match bits {
            8 => ("al", "ah"),
            16 => ("ax", "dx"),
            32 => ("eax", "edx"),
            64 => ("rax", "rdx"),
            _ => return None,
        };
        let (lo, hi) =
            Self::widening_product(self.read(low)?, self.value(source, bits)?, bits, signed);
        let needed = if signed {
            let extended = Value::binary(
                BitOp::ArithmeticShiftRight,
                lo.clone(),
                Value::constant(i64::from(bits) - 1, bits),
            );
            Value::not_equal(hi.clone(), extended)
        } else {
            Value::not_equal(hi.clone(), Value::constant(0, bits))
        };
        let mut transfers = self.write(low, lo)?;
        transfers.extend(self.write(high, hi)?);
        transfers.push(Transfer::new(Location::Flag(Flag::Carry), needed.clone()));
        transfers.push(Transfer::new(Location::Flag(Flag::Overflow), needed));
        for flag in [Flag::Zero, Flag::Sign] {
            transfers.push(Transfer::new(
                Location::Flag(flag),
                Value::Undefined { bits: 1 },
            ));
        }
        Some(Effect::transfers(transfers))
    }

    /// `shrd` and `shld`: `destination` shifted by `count`, filled from `source`. A
    /// count of zero changes nothing, flags included.
    fn double_shift(&self, op: DoubleShift, operands: &[Operand], bits: u16) -> Option<Effect> {
        let [destination, source, count] = operands else {
            return None;
        };
        let mask = if bits == 64 { 63 } else { 31 };
        let count = Value::and(
            self.value(count, bits)?.zero_extend(bits),
            Value::constant(mask, bits),
        );
        let a = self.value(destination, bits)?;
        let s = self.value(source, bits)?;
        let one = Value::constant(1, bits);
        let (shifted, last_out) = if bits == 16 {
            // A word's count is masked to five bits, past the width: the two words
            // are shifted together as one double word, where every count is below
            // the width. A count of 16 leaves the source; past it the processor
            // leaves the result undefined.
            let joined = |high: &Value, low: &Value| {
                Value::or(
                    Value::binary(
                        BitOp::ShiftLeft,
                        high.clone().zero_extend(32),
                        Value::constant(16, 32),
                    ),
                    low.clone().zero_extend(32),
                )
            };
            let count = count.clone().zero_extend(32);
            let one = Value::constant(1, 32);
            let five = Value::constant(31, 32);
            if op == DoubleShift::Right {
                let both = joined(&s, &a);
                (
                    Value::binary(BitOp::LogicalShiftRight, both.clone(), count.clone())
                        .truncate(16),
                    Value::binary(
                        BitOp::LogicalShiftRight,
                        both,
                        Value::and(Value::subtract(count, one), five),
                    )
                    .truncate(16),
                )
            } else {
                let both = joined(&a, &s);
                (
                    Value::binary(
                        BitOp::LogicalShiftRight,
                        Value::binary(BitOp::ShiftLeft, both.clone(), count.clone()),
                        Value::constant(16, 32),
                    )
                    .truncate(16),
                    Value::binary(
                        BitOp::LogicalShiftRight,
                        both,
                        Value::and(Value::subtract(Value::constant(32, 32), count), five),
                    )
                    .truncate(16),
                )
            }
        } else {
            // A count is masked below the width, so only a count of zero, whose arm
            // is discarded, would shift by the whole width; it is masked too, as the
            // semantic program requires every shift amount below the width.
            let width = Value::constant(i64::from(bits), bits);
            let back = Value::and(
                Value::subtract(width, count.clone()),
                Value::constant(mask, bits),
            );
            if op == DoubleShift::Right {
                (
                    Value::or(
                        Value::binary(BitOp::LogicalShiftRight, a.clone(), count.clone()),
                        Value::binary(BitOp::ShiftLeft, s, back.clone()),
                    ),
                    Value::binary(
                        BitOp::LogicalShiftRight,
                        a.clone(),
                        Value::and(
                            Value::subtract(count.clone(), one.clone()),
                            Value::constant(mask, bits),
                        ),
                    ),
                )
            } else {
                (
                    Value::or(
                        Value::binary(BitOp::ShiftLeft, a.clone(), count.clone()),
                        Value::binary(BitOp::LogicalShiftRight, s, back.clone()),
                    ),
                    Value::binary(BitOp::LogicalShiftRight, a.clone(), back),
                )
            }
        };
        let unshifted = count.is_zero();
        let r = Value::select(unshifted.clone(), a.clone(), shifted);
        let carry = Value::and(last_out, one).truncate(1);
        // A shift by one overflows when the sign changes; past one the
        // processor leaves the flag undefined, and the same test serves.
        let overflow = Value::xor(r.clone(), a).is_negative();
        let mut transfers = self.store(destination, r.clone())?;
        for transfer in flags::with_carry(&r, carry, overflow) {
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
        if sse::KNOWN.contains(&mnemonic.as_str()) {
            return self.sse(&mnemonic, &operands);
        }
        let bits = self.width(&operands, suffix);
        let word = self.bits;
        let mnemonic = mnemonic.as_str();
        // The families lifted by one helper each, whatever their operands.
        if let Some(op) = Arithmetic::from_mnemonic(mnemonic) {
            return self.arithmetic(op, &operands, bits);
        }
        if let Some(op) = Shift::from_mnemonic(mnemonic) {
            return self.shift(op, &operands, bits);
        }
        if let Some(op) = CarryOp::from_mnemonic(mnemonic) {
            return self.with_carry(op, &operands, bits);
        }
        if let Some(op) = DoubleShift::from_mnemonic(mnemonic) {
            return self.double_shift(op, &operands, bits);
        }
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
            ("adcx", _) => self.add_one_flag(Flag::Carry, &operands, bits),
            ("adox", _) => self.add_one_flag(Flag::Overflow, &operands, bits),
            ("mul", [source]) => self.widening_multiply(source, bits, false),
            ("imul", [source]) => self.widening_multiply(source, bits, true),
            // BMI2 `mulx high, low, source`: `rdx` times `source`, no flags. When both
            // destinations are one register it holds the high half.
            ("mulx", [high, low, source]) => {
                let d = if bits == 64 { "rdx" } else { "edx" };
                let (lo, hi) =
                    Self::widening_product(self.read(d)?, self.value(source, bits)?, bits, false);
                let mut transfers = self.store(low, lo)?;
                transfers.extend(self.store(high, hi)?);
                Some(Effect::transfers(transfers))
            }
            // BMI2's shifts and rotate: no flags.
            ("rorx" | "shlx" | "shrx" | "sarx", [destination, source, count]) => {
                let mask = if bits == 64 { 63 } else { 31 };
                let count = Value::and(
                    self.value(count, bits)?.zero_extend(bits),
                    Value::constant(mask, bits),
                );
                let op = match mnemonic {
                    "rorx" => BitOp::RotateRight,
                    "shlx" => BitOp::ShiftLeft,
                    "shrx" => BitOp::LogicalShiftRight,
                    _ => BitOp::ArithmeticShiftRight,
                };
                let r = Value::binary(op, self.value(source, bits)?, count);
                Some(Effect::transfers(self.store(destination, r)?))
            }
            // BMI1 `andn dst, a, b`: `~a & b`.
            ("andn", [destination, a, b]) => {
                let r = Value::and(
                    Value::complement(self.value(a, bits)?),
                    self.value(b, bits)?,
                );
                let mut transfers = self.store(destination, r.clone())?;
                transfers.extend(flags::logic(&r));
                Some(Effect::transfers(transfers))
            }
            // BMI2 `bzhi dst, src, index`: `src` with the bits from `index[7:0]` up
            // cleared. Carry says the index was past the top.
            ("bzhi", [destination, source, index]) => {
                let n = Value::and(
                    self.value(index, bits)?.zero_extend(bits),
                    Value::constant(0xff, bits),
                );
                let inside = Value::compare(
                    Comparison::UnsignedLess,
                    n.clone(),
                    Value::constant(i64::from(bits), bits),
                );
                let s = self.value(source, bits)?;
                // Below the width, as every shift must be; past it the source is kept.
                let below = Value::and(n, Value::constant(i64::from(bits) - 1, bits));
                let kept = Value::subtract(
                    Value::binary(BitOp::ShiftLeft, Value::constant(1, bits), below),
                    Value::constant(1, bits),
                );
                let r = Value::select(inside.clone(), Value::and(s.clone(), kept), s);
                let mut transfers = self.store(destination, r.clone())?;
                transfers.extend(flags::logic(&r).into_iter().map(|t| {
                    if t.destination == Location::Flag(Flag::Carry) {
                        Transfer::new(
                            t.destination,
                            Value::equal(inside.clone(), Value::bit(false)),
                        )
                    } else {
                        t
                    }
                }));
                Some(Effect::transfers(transfers))
            }
            // `bt base, offset`: the carry is the bit of `base` at `offset`. With a
            // register offset into memory the bit can lie outside the operand, which is
            // not lifted.
            ("bt", [base, offset]) => {
                if matches!(base, Operand::Memory(_)) && !matches!(offset, Operand::Immediate(_)) {
                    return None;
                }
                let mask = i64::from(bits) - 1;
                let at = Value::and(
                    self.value(offset, bits)?.zero_extend(bits),
                    Value::constant(mask, bits),
                );
                let bit = Value::and(
                    Value::binary(BitOp::LogicalShiftRight, self.value(base, bits)?, at),
                    Value::constant(1, bits),
                )
                .truncate(1);
                let mut transfers = vec![Transfer::new(Location::Flag(Flag::Carry), bit)];
                for flag in [Flag::Sign, Flag::Overflow] {
                    transfers.push(Transfer::new(
                        Location::Flag(flag),
                        Value::Undefined { bits: 1 },
                    ));
                }
                Some(Effect::transfers(transfers))
            }
            ("clc" | "stc" | "cmc", []) => {
                let carry = match mnemonic {
                    "clc" => Value::bit(false),
                    "stc" => Value::bit(true),
                    _ => Value::equal(Value::flag(Flag::Carry), Value::bit(false)),
                };
                Some(Effect::transfers(vec![Transfer::new(
                    Location::Flag(Flag::Carry),
                    carry,
                )]))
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
                let guard = X86Condition::from_name(&mnemonic[1..])?.test();
                Some(
                    Effect::control(ControlEffect::Jump(self.target(target)?), Vec::new())
                        .guarded(guard),
                )
            }
            (_, [destination, source]) if mnemonic.starts_with("cmov") => {
                let condition = X86Condition::from_name(&mnemonic[4..])?.test();
                let value = Value::select(
                    condition,
                    self.value(source, bits)?,
                    self.value(destination, bits)?,
                );
                Some(Effect::transfers(self.store(destination, value)?))
            }
            (_, [destination]) if mnemonic.starts_with("set") => {
                let condition = X86Condition::from_name(&mnemonic[3..])?.test();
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
