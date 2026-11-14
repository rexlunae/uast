//! The flag transfers arithmetic shares across x86 and Arm, and their condition codes.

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

/// The zero and sign flags of `result`, with `carry` as the carry flag and overflow
/// left undefined (a double shift, a bit test's neighbours).
pub(crate) fn with_carry(result: &Value, carry: Value) -> Vec<Transfer> {
    let mut transfers = zero_and_sign(result).to_vec();
    transfers.push(set(Flag::Carry, carry));
    transfers.push(set(Flag::Overflow, Value::Undefined { bits: 1 }));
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

fn flag(flag: Flag) -> Value {
    Value::flag(flag)
}

fn not(value: Value) -> Value {
    Value::equal(value, Value::bit(false))
}

/// `sign != overflow`: signed less than, after a comparison.
fn less() -> Value {
    Value::not_equal(flag(Flag::Sign), flag(Flag::Overflow))
}

/// The condition an x86 condition code (`e`, `l`, `nbe` …) tests, as one bit.
pub(crate) fn x86_condition(code: &str) -> Option<Value> {
    Some(match code {
        "o" => flag(Flag::Overflow),
        "no" => not(flag(Flag::Overflow)),
        "b" | "c" | "nae" => flag(Flag::Carry),
        "ae" | "nb" | "nc" => not(flag(Flag::Carry)),
        "e" | "z" => flag(Flag::Zero),
        "ne" | "nz" => not(flag(Flag::Zero)),
        "be" | "na" => Value::or(flag(Flag::Carry), flag(Flag::Zero)),
        "a" | "nbe" => not(Value::or(flag(Flag::Carry), flag(Flag::Zero))),
        "s" => flag(Flag::Sign),
        "ns" => not(flag(Flag::Sign)),
        "l" | "nge" => less(),
        "ge" | "nl" => not(less()),
        "le" | "ng" => Value::or(flag(Flag::Zero), less()),
        "g" | "nle" => not(Value::or(flag(Flag::Zero), less())),
        _ => return None,
    })
}

/// The condition an Arm or AArch64 condition code (`eq`, `hs`, `gt` …) tests, as one
/// bit; `al` is `None`'s opposite, an always-true bit.
pub(crate) fn arm_condition(code: &str) -> Option<Value> {
    Some(match code {
        "eq" => flag(Flag::Zero),
        "ne" => not(flag(Flag::Zero)),
        "cs" | "hs" => flag(Flag::Carry),
        "cc" | "lo" => not(flag(Flag::Carry)),
        "mi" => flag(Flag::Sign),
        "pl" => not(flag(Flag::Sign)),
        "vs" => flag(Flag::Overflow),
        "vc" => not(flag(Flag::Overflow)),
        "hi" => Value::and(flag(Flag::Carry), not(flag(Flag::Zero))),
        "ls" => Value::or(not(flag(Flag::Carry)), flag(Flag::Zero)),
        "ge" => not(less()),
        "lt" => less(),
        "gt" => Value::and(not(flag(Flag::Zero)), not(less())),
        "le" => Value::or(flag(Flag::Zero), less()),
        "al" => Value::bit(true),
        _ => return None,
    })
}

/// The Arm condition codes, for splitting a suffix off a mnemonic.
pub(crate) const ARM_CONDITIONS: [&str; 17] = [
    "eq", "ne", "cs", "hs", "cc", "lo", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le",
    "al",
];
