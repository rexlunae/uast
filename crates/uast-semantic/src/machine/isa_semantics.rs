use super::{
    BitOp, Effect, InstructionView, Location, MemoryOperand, Operand, RegisterRef, ShiftKind,
    Transfer, Value,
};
use uast_core::ByteOrder;

/// One instruction set's lifting table, and the register file it reads.
///
/// Each instruction set answers the same questions — what a register name denotes,
/// how wide its writes are, what an instruction does — from different tables, so they
/// share this trait and its provided methods for the parts that are common: reading and
/// writing registers, and forming addresses.
pub(crate) trait IsaSemantics {
    /// The width of an address and a general register.
    fn word_bits(&self) -> u16;

    /// The order the program's memory accesses use.
    fn byte_order(&self) -> ByteOrder;

    /// The register slice `name` denotes, or `None` when it names no register this
    /// table knows.
    fn register(&self, name: &str) -> Option<RegisterRef>;

    /// Whether `name` reads as zero and ignores writes (`xzr`, RISC-V `zero`).
    fn is_zero(&self, _name: &str) -> bool {
        false
    }

    /// What reading `name` gives when it names the program counter (`rip`, `pc`).
    fn program_counter(&self, _name: &str) -> Option<Value> {
        None
    }

    /// The whole register a write to `slice` writes, zero-extended, when the
    /// instruction set widens writes to it (x86-64's `eax`, AArch64's `w0`).
    fn widened(&self, _slice: &RegisterRef) -> Option<RegisterRef> {
        None
    }

    /// What `view` does, or `None` when it is outside the table.
    fn lift(&self, view: &InstructionView) -> Option<Effect>;

    /// What reading register `name` gives.
    fn read(&self, name: &str) -> Option<Value> {
        if let Some(value) = self.program_counter(name) {
            return Some(value);
        }
        if self.is_zero(name) {
            let bits = self.register(name).map_or(self.word_bits(), |r| r.bits);
            return Some(Value::constant(0, bits));
        }
        self.register(name).map(Value::register)
    }

    /// The width of register `name`.
    fn bits_of(&self, name: &str) -> Option<u16> {
        self.register(name).map(|register| register.bits)
    }

    /// The transfers that write `value` to register `name`: none for a zero register,
    /// the whole register when writes widen.
    fn write(&self, name: &str, value: Value) -> Option<Vec<Transfer>> {
        if self.is_zero(name) {
            return Some(Vec::new());
        }
        let slice = self.register(name)?;
        let (register, value) = match self.widened(&slice) {
            Some(whole) => {
                let bits = whole.bits;
                (whole, value.zero_extend(slice.bits).zero_extend(bits))
            }
            None => {
                let bits = slice.bits;
                (slice, value.zero_extend(bits))
            }
        };
        Some(vec![Transfer::new(Location::Register(register), value)])
    }

    /// The scaled, shifted or extended index of `memory`, at the word width.
    fn index(&self, memory: &MemoryOperand) -> Option<Option<Value>> {
        let Some(name) = &memory.index else {
            return Some(None);
        };
        let word = self.word_bits();
        let mut index = self.read(name)?;
        let mut shift = 0;
        match memory.index_shift {
            Some((ShiftKind::SignExtend(bits), amount)) => {
                index = index.truncate(bits).sign_extend(word);
                shift = amount;
            }
            Some((ShiftKind::ZeroExtend(bits), amount)) => {
                index = index.truncate(bits).zero_extend(word);
                shift = amount;
            }
            Some((ShiftKind::ShiftLeft, amount)) => {
                index = index.zero_extend(word);
                shift = amount;
            }
            Some(_) => return None,
            None => index = index.zero_extend(word),
        }
        if shift != 0 {
            index = Value::binary(BitOp::ShiftLeft, index, Value::constant(shift, word));
        }
        if memory.scale > 1 {
            index = Value::binary(
                BitOp::Multiply,
                index,
                Value::constant(memory.scale as i64, word),
            );
        }
        if memory.index_negated {
            index = Value::negate(index);
        }
        Some(Some(index))
    }

    /// The address `memory` refers to, and the transfers its writeback makes; `None`
    /// for a reference the table cannot form (a segment override).
    fn address(&self, memory: &MemoryOperand) -> Option<(Value, Vec<Transfer>)> {
        if memory.segment.is_some() || memory.unknown {
            return None;
        }
        let word = self.word_bits();
        let base = match &memory.base {
            // `sym(%rip)` is the symbol's address: the assembler computes the
            // displacement from the next instruction to it.
            Some(name)
                if memory.symbol.is_some()
                    && !memory.relocation
                    && self.program_counter(name).is_some() =>
            {
                None
            }
            Some(name) => Some(self.read(name)?.zero_extend(word)),
            None => None,
        };
        let mut offset: Vec<Value> = Vec::new();
        if let Some(index) = self.index(memory)? {
            offset.push(index);
        }
        if memory.displacement != 0 {
            offset.push(Value::constant(memory.displacement, word));
        }
        if let Some(node) = memory.symbol {
            offset.push(if memory.relocation {
                Value::Relocation { node, bits: word }
            } else {
                Value::Symbol { node, bits: word }
            });
        }
        let sum = |parts: Vec<Value>| {
            parts
                .into_iter()
                .reduce(Value::sum)
                .unwrap_or_else(|| Value::constant(0, word))
        };
        let full = sum(base.iter().cloned().chain(offset.iter().cloned()).collect());
        let mut writeback = Vec::new();
        if memory.writeback
            && let Some(name) = &memory.base
        {
            writeback = self.write(name, full.clone())?;
        }
        let at = if memory.post_index {
            base.unwrap_or_else(|| Value::constant(0, word))
        } else {
            full
        };
        Some((at, writeback))
    }

    /// `bytes` bytes at `memory`, and the writeback transfers.
    fn access(&self, memory: &MemoryOperand, bytes: u16) -> Option<(Location, Vec<Transfer>)> {
        let (address, writeback) = self.address(memory)?;
        Some((
            Location::memory(address, bytes, self.byte_order()),
            writeback,
        ))
    }

    /// What `operand` gives, read at `bits`: a register, a constant, a load or a
    /// symbol's address. Writeback is not allowed here.
    fn value(&self, operand: &Operand, bits: u16) -> Option<Value> {
        match operand {
            Operand::Register(name) => self.read(name),
            Operand::Immediate(value) => Some(Value::constant(*value, bits)),
            Operand::Memory(memory) if !memory.writeback => {
                let bytes = memory.size.unwrap_or(bits / 8);
                let (location, _) = self.access(memory, bytes)?;
                Some(Value::read(location))
            }
            Operand::Symbol(node, _) => Some(Value::Symbol {
                node: *node,
                bits: self.word_bits(),
            }),
            Operand::Relocation(node) => Some(Value::Relocation { node: *node, bits }),
            _ => None,
        }
    }
}
