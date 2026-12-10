//! The flag transfers arithmetic shares across x86 and Arm, and the tests their
//! condition codes ([`ArmCondition`](super::ArmCondition),
//! [`X86Condition`](super::X86Condition)) make of them.

use super::{Comparison, Flag, Location, Transfer, Value};

fn set(flag: Flag, value: Value) -> Transfer {
    Transfer::new(Location::Flag(flag), value)
}

/// The zero and sign flags of `result`.
fn zero_and_sign(result: &Value) -> [Transfer; 2] {
    [
        set(Flag::Zero, result.clone().is_zero()),
        set(Flag::Sign, result.clone().is_negative()),
    ]
}

/// The flags of `a + b = result`.
pub(crate) fn add(a: &Value, b: &Value, result: &Value) -> Vec<Transfer> {
    let carry = Value::compare(Comparison::UnsignedLess, result.clone(), a.clone());
    let overflow = Value::and(
        Value::xor(a.clone(), result.clone()),
        Value::xor(b.clone(), result.clone()),
    )
    .is_negative();
    let mut transfers = zero_and_sign(result).to_vec();
    transfers.push(set(Flag::Carry, carry));
    transfers.push(set(Flag::Overflow, overflow));
    transfers
}

/// The flags of `a - b = result`. `borrow` says whether the carry flag holds the
/// borrow (x86) or its inverse (Arm).
pub(crate) fn subtract(a: &Value, b: &Value, result: &Value, borrow: bool) -> Vec<Transfer> {
    let carry = if borrow {
        Value::compare(Comparison::UnsignedLess, a.clone(), b.clone())
    } else {
        Value::compare(Comparison::UnsignedLessOrEqual, b.clone(), a.clone())
    };
    let overflow = Value::and(
        Value::xor(a.clone(), b.clone()),
        Value::xor(a.clone(), result.clone()),
    )
    .is_negative();
    let mut transfers = zero_and_sign(result).to_vec();
    transfers.push(set(Flag::Carry, carry));
    transfers.push(set(Flag::Overflow, overflow));
    transfers
}

/// The carry out of `a + b + carry = result`, where `carry` is one bit: the sum wrapped
/// below `a`, or the carry in made it wrap all the way round to `a`.
pub(crate) fn carry_out(a: &Value, carry: &Value, result: &Value) -> Value {
    Value::or(
        Value::compare(Comparison::UnsignedLess, result.clone(), a.clone()),
        Value::and(carry.clone(), Value::equal(result.clone(), a.clone())),
    )
}

/// The flags of `a + b + carry = result` (x86 `adc`), where `carry` is one bit.
pub(crate) fn add_with_carry(a: &Value, b: &Value, carry: &Value, result: &Value) -> Vec<Transfer> {
    let overflow = Value::and(
        Value::xor(a.clone(), result.clone()),
        Value::xor(b.clone(), result.clone()),
    )
    .is_negative();
    let mut transfers = zero_and_sign(result).to_vec();
    transfers.push(set(Flag::Carry, carry_out(a, carry, result)));
    transfers.push(set(Flag::Overflow, overflow));
    transfers
}

/// The flags of `a - b - borrow = result` (x86 `sbb`), where `borrow` is one bit and
/// the carry flag holds the borrow out.
pub(crate) fn subtract_with_borrow(
    a: &Value,
    b: &Value,
    borrow: &Value,
    result: &Value,
) -> Vec<Transfer> {
    let out = Value::or(
        Value::compare(Comparison::UnsignedLess, a.clone(), b.clone()),
        Value::and(borrow.clone(), Value::equal(a.clone(), b.clone())),
    );
    let overflow = Value::and(
        Value::xor(a.clone(), b.clone()),
        Value::xor(a.clone(), result.clone()),
    )
    .is_negative();
    let mut transfers = zero_and_sign(result).to_vec();
    transfers.push(set(Flag::Carry, out));
    transfers.push(set(Flag::Overflow, overflow));
    transfers
}

/// The zero and sign flags of `result`, with `carry` and `overflow` as the carry
/// and overflow flags (a double shift).
pub(crate) fn with_carry(result: &Value, carry: Value, overflow: Value) -> Vec<Transfer> {
    let mut transfers = zero_and_sign(result).to_vec();
    transfers.push(set(Flag::Carry, carry));
    transfers.push(set(Flag::Overflow, overflow));
    transfers
}

/// The flags of a logical operation's `result`: carry and overflow clear.
pub(crate) fn logic(result: &Value) -> Vec<Transfer> {
    let mut transfers = zero_and_sign(result).to_vec();
    transfers.push(set(Flag::Carry, Value::bit(false)));
    transfers.push(set(Flag::Overflow, Value::bit(false)));
    transfers
}

/// The zero and sign flags of `result`, with carry and overflow left undefined (an
/// x86 shift by an amount not known to be one).
pub(crate) fn shift(result: &Value) -> Vec<Transfer> {
    let mut transfers = zero_and_sign(result).to_vec();
    transfers.push(set(Flag::Carry, Value::Undefined { bits: 1 }));
    transfers.push(set(Flag::Overflow, Value::Undefined { bits: 1 }));
    transfers
}

/// `value == 0`, as one bit.
pub(crate) fn not(value: Value) -> Value {
    Value::equal(value, Value::bit(false))
}

/// `sign != overflow`: signed less than, after a comparison.
pub(crate) fn less() -> Value {
    Value::not_equal(Value::flag(Flag::Sign), Value::flag(Flag::Overflow))
}
