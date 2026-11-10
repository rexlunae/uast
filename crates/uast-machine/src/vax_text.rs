//! VAX instructions in the syntax GNU `as` reads and `objdump` prints.
//!
//! The `vax-disassembler` crate prints DEC's MACRO-32 notation (`S^#63`, `B^-4(R2)`,
//! `@#1234`). GNU writes immediates with `$`, deferral with `*` and no displacement
//! sizes, and a PC-relative operand as the address it reaches, so the instruction is
//! printed here from the decoded operands instead.

use std::fmt::Write;
use vax_disassembler::operand::{IndexedOperand, Operand, Register};
use vax_disassembler::{DataValue, Instruction};

/// `instruction`, decoded at `address`, as GNU writes it.
pub(crate) fn gnu(instruction: &Instruction, address: u64) -> String {
    let operands = instruction.operands();
    let operand_bytes: usize = operands.iter().map(Operand::len).sum();
    // The opcode is one byte, or two after an 0xFD-0xFF escape.
    let mut end = address.wrapping_add((instruction.len() - operand_bytes) as u64);
    let mut text = instruction.opcode().to_string().to_ascii_lowercase();
    for (index, operand) in operands.iter().enumerate() {
        end = end.wrapping_add(operand.len() as u64);
        text.push_str(if index == 0 { " " } else { "," });
        push_operand(&mut text, operand, end);
    }
    text
}

/// One operand, whose bytes end at `end`: a PC-relative operand is written as the
/// address it reaches, which is counted from the end of its own bytes.
fn push_operand(text: &mut String, operand: &Operand, end: u64) {
    let relative = |displacement: i64| reached(end, displacement);
    let _ = match *operand {
        Operand::Undefined => Ok(()),
        Operand::Literal(value) => write!(text, "$0x{value:x}"),
        Operand::Indexed(base, index) => {
            push_indexed(text, base, end);
            write!(text, "[{}]", name(index))
        }
        Operand::Register(register) => write!(text, "{}", name(register)),
        Operand::RegisterDeferred(register) => write!(text, "({})", name(register)),
        Operand::AutoDecrement(register) => write!(text, "-({})", name(register)),
        Operand::AutoIncrement(register) => write!(text, "({})+", name(register)),
        Operand::AutoIncrementDeferred(register) => write!(text, "*({})+", name(register)),
        Operand::ByteDisplacement(value, register) => {
            displaced(text, "", value.into(), register, relative)
        }
        Operand::ByteDisplacementDeferred(value, register) => {
            displaced(text, "*", value.into(), register, relative)
        }
        Operand::WordDisplacement(value, register) => {
            displaced(text, "", value.into(), register, relative)
        }
        Operand::WordDisplacementDeferred(value, register) => {
            displaced(text, "*", value.into(), register, relative)
        }
        Operand::LongwordDisplacement(value, register) => {
            displaced(text, "", value.into(), register, relative)
        }
        Operand::LongwordDisplacementDeferred(value, register) => {
            displaced(text, "*", value.into(), register, relative)
        }
        Operand::Immediate(value) => {
            text.push('$');
            push_value(text, &value)
        }
        Operand::Absolute(address) => write!(text, "*$0x{address:x}"),
        Operand::Branch(value) => {
            let displacement = match value {
                DataValue::Byte(value) => i64::from(value),
                DataValue::Word(value) => i64::from(value),
                DataValue::Longword(value) => i64::from(value),
                _ => 0,
            };
            write!(text, "0x{:x}", relative(displacement))
        }
    };
}

/// The address `displacement` reaches from `end`, in the VAX's 32-bit address space.
fn reached(end: u64, displacement: i64) -> u64 {
    u64::from(end.wrapping_add(displacement as u64) as u32)
}

/// The base of an indexed operand, `base[index]`, which is one of the memory modes.
fn push_indexed(text: &mut String, base: IndexedOperand, end: u64) {
    // The index register's byte comes first, so the base's own bytes end where the
    // operand does.
    let relative = |displacement: i64| reached(end, displacement);
    let _ = match base {
        IndexedOperand::RegisterDeferred(register) => write!(text, "({})", name(register)),
        IndexedOperand::AutoDecrement(register) => write!(text, "-({})", name(register)),
        IndexedOperand::AutoIncrement(register) => write!(text, "({})+", name(register)),
        IndexedOperand::AutoIncrementDeferred(register) => {
            write!(text, "*({})+", name(register))
        }
        IndexedOperand::ByteDisplacement(value, register) => {
            displaced(text, "", value.into(), register, relative)
        }
        IndexedOperand::ByteDisplacementDeferred(value, register) => {
            displaced(text, "*", value.into(), register, relative)
        }
        IndexedOperand::WordDisplacement(value, register) => {
            displaced(text, "", value.into(), register, relative)
        }
        IndexedOperand::WordDisplacementDeferred(value, register) => {
            displaced(text, "*", value.into(), register, relative)
        }
        IndexedOperand::LongwordDisplacement(value, register) => {
            displaced(text, "", value.into(), register, relative)
        }
        IndexedOperand::LongwordDisplacementDeferred(value, register) => {
            displaced(text, "*", value.into(), register, relative)
        }
        IndexedOperand::Absolute(address) => write!(text, "*$0x{address:x}"),
    };
}

/// `displacement(register)`, or for the PC the address it reaches, after `deferral`
/// (`*` when the operand is the address stored there).
fn displaced(
    text: &mut String,
    deferral: &str,
    displacement: i64,
    register: Register,
    relative: impl Fn(i64) -> u64,
) -> std::fmt::Result {
    if register == Register::PC {
        write!(text, "{deferral}0x{:x}", relative(displacement))
    } else {
        write!(text, "{deferral}{displacement}({})", name(register))
    }
}

/// An immediate's value: integers in hexadecimal, as their bits; floating-point values
/// as the decoder prints them.
fn push_value(text: &mut String, value: &DataValue) -> std::fmt::Result {
    match *value {
        DataValue::Byte(value) => write!(text, "0x{:x}", value as u8),
        DataValue::Word(value) => write!(text, "0x{:x}", value as u16),
        DataValue::Longword(value) => write!(text, "0x{:x}", value as u32),
        DataValue::Quadword(value) => write!(text, "0x{:x}", value as u64),
        DataValue::Octoword(value) => write!(text, "0x{:x}", value as u128),
        ref other => write!(text, "{other}"),
    }
}

/// A register as GNU names it: `r0`…`r11`, `ap`, `fp`, `sp`, `pc`.
fn name(register: Register) -> String {
    register.to_string().to_ascii_lowercase()
}
