//! The SSE, SSE2, SSSE3 and SSE4.1 instructions on `xmm` registers: moves,
//! bitwise operations, lane-wise arithmetic, comparisons and shifts as
//! [`Value::Lanes`], and the shuffles, unpacks, byte shifts, inserts and extracts
//! as the bits they move.
//!
//! Nothing here branches on a value: a choice per lane (`pshufb`'s zeroed
//! bytes, a shift count past the lane) is a [`Value::Select`], which the
//! translation computes with masks, so code written to run in constant time
//! still does.
use super::X86;
use crate::machine::{BitOp, Comparison, Effect, IsaSemantics, LaneOp, Operand, Value};

/// The mnemonics this file lifts, which an AT&T size suffix never ends: `movq`
/// and `psllq` are themselves, not `mov` and `psll` on quads.
pub(super) const KNOWN: &[&str] = &[
    "movdqa",
    "movdqu",
    "movaps",
    "movups",
    "movapd",
    "movupd",
    "lddqu",
    "movntdq",
    "movntps",
    "movd",
    "movq",
    "pxor",
    "xorps",
    "xorpd",
    "pand",
    "andps",
    "andpd",
    "por",
    "orps",
    "orpd",
    "pandn",
    "andnps",
    "andnpd",
    "paddb",
    "paddw",
    "paddd",
    "paddq",
    "psubb",
    "psubw",
    "psubd",
    "psubq",
    "pmullw",
    "pmulld",
    "pmuludq",
    "pcmpeqb",
    "pcmpeqw",
    "pcmpeqd",
    "pcmpeqq",
    "pcmpgtb",
    "pcmpgtw",
    "pcmpgtd",
    "pcmpgtq",
    "psllw",
    "pslld",
    "psllq",
    "psrlw",
    "psrld",
    "psrlq",
    "psraw",
    "psrad",
    "pslldq",
    "psrldq",
    "pshufd",
    "pshuflw",
    "pshufhw",
    "shufps",
    "punpcklbw",
    "punpcklwd",
    "punpckldq",
    "punpcklqdq",
    "punpckhbw",
    "punpckhwd",
    "punpckhdq",
    "punpckhqdq",
    "palignr",
    "pshufb",
    "pextrb",
    "pextrw",
    "pextrd",
    "pextrq",
    "pinsrb",
    "pinsrw",
    "pinsrd",
    "pinsrq",
    "pmovmskb",
];

const WIDTH: u16 = 128;

/// The lane width a mnemonic's last letters name (`paddd`: 32).
fn lane_bits(mnemonic: &str) -> Option<u16> {
    Some(match mnemonic.chars().last()? {
        'b' => 8,
        'w' => 16,
        'd' => 32,
        'q' => 64,
        _ => return None,
    })
}

/// Lane `index` of the `bits`-wide lanes of the 128-bit `value`.
fn lane(value: &Value, index: u16, bits: u16) -> Value {
    let shifted = if index == 0 {
        value.clone()
    } else {
        Value::binary(
            BitOp::LogicalShiftRight,
            value.clone(),
            Value::constant(i64::from(index * bits), WIDTH),
        )
    };
    shifted.truncate(bits)
}

/// The `bits`-wide value made of `pieces`, the first in the lowest bits.
fn assemble(pieces: Vec<Value>, bits: u16) -> Value {
    let mut offset = 0;
    let mut whole: Option<Value> = None;
    for piece in pieces {
        let width = piece.bits();
        let mut placed = piece.zero_extend(bits);
        if offset > 0 {
            placed = Value::binary(
                BitOp::ShiftLeft,
                placed,
                Value::constant(i64::from(offset), bits),
            );
        }
        offset += width;
        whole = Some(match whole {
            None => placed,
            Some(sum) => Value::or(sum, placed),
        });
    }
    whole.unwrap_or_else(|| Value::constant(0, bits))
}

/// A shift of the whole 128 bits by a constant amount: zero once it reaches
/// the width.
fn shift_whole(op: BitOp, value: Value, amount: u64) -> Value {
    match amount {
        0 => value,
        n if n >= u64::from(WIDTH) => Value::constant(0, WIDTH),
        n => Value::binary(op, value, Value::constant(n as i64, WIDTH)),
    }
}

impl X86 {
    /// Whether `operand` is an `xmm` register.
    fn is_xmm(&self, operand: &Operand) -> bool {
        operand
            .as_register()
            .and_then(|name| self.register(name))
            .is_some_and(|r| r.name.starts_with("zmm") && r.bits == WIDTH)
    }

    /// The 128 bits `operand` holds: an `xmm` register or 16 bytes of memory.
    fn vector(&self, operand: &Operand) -> Option<Value> {
        match operand {
            Operand::Register(_) if !self.is_xmm(operand) => None,
            _ => self.value(operand, WIDTH),
        }
    }

    fn put(&self, destination: &Operand, value: Value) -> Option<Effect> {
        Some(Effect::transfers(self.store(destination, value)?))
    }

    /// What the SSE instruction `mnemonic` (one of [`KNOWN`]) does to `operands`,
    /// in Intel order.
    pub(super) fn sse(&self, mnemonic: &str, operands: &[Operand]) -> Option<Effect> {
        let lanes_of = |bits: u16| WIDTH / bits;
        match (mnemonic, operands) {
            (
                "movdqa" | "movdqu" | "movaps" | "movups" | "movapd" | "movupd" | "lddqu"
                | "movntdq" | "movntps",
                [destination, source],
            ) => self.put(destination, self.vector(source)?),
            ("movd" | "movq", [destination, source]) => {
                let bits = if mnemonic == "movd" { 32 } else { 64 };
                if self.is_xmm(destination) {
                    let value = if self.is_xmm(source) {
                        self.vector(source)?.truncate(bits)
                    } else {
                        self.value(source, bits)?
                    };
                    self.put(destination, value.zero_extend(WIDTH))
                } else if self.is_xmm(source) {
                    self.put(destination, self.vector(source)?.truncate(bits))
                } else {
                    // `movq %rax, %rbx` in AT&T: a plain move.
                    self.put(destination, self.value(source, bits)?)
                }
            }
            ("pxor" | "xorps" | "xorpd", [destination, source])
                if destination.as_register().is_some()
                    && destination.as_register() == source.as_register() =>
            {
                self.put(destination, Value::constant(0, WIDTH))
            }
            (
                "pxor" | "xorps" | "xorpd" | "pand" | "andps" | "andpd" | "por" | "orps" | "orpd",
                [destination, source],
            ) => {
                let (a, b) = (self.vector(destination)?, self.vector(source)?);
                let value = match &mnemonic[1..3] {
                    "xo" | "or" if mnemonic.contains("xor") => Value::xor(a, b),
                    _ if mnemonic.contains("and") => Value::and(a, b),
                    _ => Value::or(a, b),
                };
                self.put(destination, value)
            }
            ("pandn" | "andnps" | "andnpd", [destination, source]) => {
                let value = Value::and(
                    Value::complement(self.vector(destination)?),
                    self.vector(source)?,
                );
                self.put(destination, value)
            }
            (
                "paddb" | "paddw" | "paddd" | "paddq" | "psubb" | "psubw" | "psubd" | "psubq"
                | "pmullw" | "pmulld",
                [destination, source],
            ) => {
                let bits = lane_bits(mnemonic)?;
                let op = match &mnemonic[..4] {
                    "padd" => BitOp::Add,
                    "psub" => BitOp::Subtract,
                    _ => BitOp::Multiply,
                };
                let value = Value::lanes(
                    LaneOp::Bit(op),
                    lanes_of(bits),
                    self.vector(destination)?,
                    self.vector(source)?,
                );
                self.put(destination, value)
            }
            // The low halves of the 64-bit lanes, multiplied into whole lanes.
            ("pmuludq", [destination, source]) => {
                let low = || Value::wide_constant(0x0000_0000_ffff_ffff_0000_0000_ffff_ffff, WIDTH);
                let value = Value::lanes(
                    LaneOp::Bit(BitOp::Multiply),
                    2,
                    Value::and(self.vector(destination)?, low()),
                    Value::and(self.vector(source)?, low()),
                );
                self.put(destination, value)
            }
            (
                "pcmpeqb" | "pcmpeqw" | "pcmpeqd" | "pcmpeqq" | "pcmpgtb" | "pcmpgtw" | "pcmpgtd"
                | "pcmpgtq",
                [destination, source],
            ) => {
                let bits = lane_bits(mnemonic)?;
                let (a, b) = (self.vector(destination)?, self.vector(source)?);
                // `a > b` lane by lane is `b < a`.
                let value = if mnemonic.starts_with("pcmpeq") {
                    Value::lanes(LaneOp::Compare(Comparison::Equal), lanes_of(bits), a, b)
                } else {
                    Value::lanes(
                        LaneOp::Compare(Comparison::SignedLess),
                        lanes_of(bits),
                        b,
                        a,
                    )
                };
                self.put(destination, value)
            }
            ("pslldq" | "psrldq", [destination, Operand::Immediate(bytes)]) => {
                let op = if mnemonic == "pslldq" {
                    BitOp::ShiftLeft
                } else {
                    BitOp::LogicalShiftRight
                };
                let amount = (*bytes as u64 & 0xff) * 8;
                self.put(
                    destination,
                    shift_whole(op, self.vector(destination)?, amount),
                )
            }
            (
                "psllw" | "pslld" | "psllq" | "psrlw" | "psrld" | "psrlq" | "psraw" | "psrad",
                [destination, count],
            ) => self.lane_shift(mnemonic, destination, count),
            ("pshufd", [destination, source, Operand::Immediate(order)]) => {
                let v = self.vector(source)?;
                let pieces = (0..4)
                    .map(|i| lane(&v, ((*order >> (2 * i)) & 3) as u16, 32))
                    .collect();
                self.put(destination, assemble(pieces, WIDTH))
            }
            ("pshuflw" | "pshufhw", [destination, source, Operand::Immediate(order)]) => {
                let v = self.vector(source)?;
                let high = mnemonic == "pshufhw";
                let base = if high { 4 } else { 0 };
                let words: Vec<Value> = (0..4)
                    .map(|i| lane(&v, base + ((*order >> (2 * i)) & 3) as u16, 16))
                    .collect();
                let shuffled = assemble(words, 64);
                let kept = lane(&v, if high { 0 } else { 1 }, 64);
                let pieces = if high {
                    vec![kept, shuffled]
                } else {
                    vec![shuffled, kept]
                };
                self.put(destination, assemble(pieces, WIDTH))
            }
            ("shufps", [destination, source, Operand::Immediate(order)]) => {
                let (a, b) = (self.vector(destination)?, self.vector(source)?);
                let pick = |from: &Value, i: i64| lane(from, ((*order >> (2 * i)) & 3) as u16, 32);
                let pieces = vec![pick(&a, 0), pick(&a, 1), pick(&b, 2), pick(&b, 3)];
                self.put(destination, assemble(pieces, WIDTH))
            }
            (
                "punpcklbw" | "punpcklwd" | "punpckldq" | "punpcklqdq" | "punpckhbw" | "punpckhwd"
                | "punpckhdq" | "punpckhqdq",
                [destination, source],
            ) => {
                let bits = match &mnemonic[7..] {
                    "bw" => 8,
                    "wd" => 16,
                    "dq" => 32,
                    _ => 64,
                };
                let half = lanes_of(bits) / 2;
                let base = if mnemonic.as_bytes()[6] == b'h' {
                    half
                } else {
                    0
                };
                let (a, b) = (self.vector(destination)?, self.vector(source)?);
                let pieces = (0..half)
                    .flat_map(|i| [lane(&a, base + i, bits), lane(&b, base + i, bits)])
                    .collect();
                self.put(destination, assemble(pieces, WIDTH))
            }
            // The 32 bytes `destination:source` shifted right by `bytes`, the low 16.
            ("palignr", [destination, source, Operand::Immediate(bytes)]) => {
                let (high, low) = (self.vector(destination)?, self.vector(source)?);
                let n = *bytes as u64 & 0xff;
                let value = match n {
                    0 => low,
                    1..=15 => Value::or(
                        shift_whole(BitOp::LogicalShiftRight, low, n * 8),
                        shift_whole(BitOp::ShiftLeft, high, 128 - n * 8),
                    ),
                    16..=31 => shift_whole(BitOp::LogicalShiftRight, high, (n - 16) * 8),
                    _ => Value::constant(0, WIDTH),
                };
                self.put(destination, value)
            }
            // Each byte the byte of `destination` its control byte's low four bits
            // name, or zero where the control byte's top bit is set.
            ("pshufb", [destination, control]) => {
                let (table, control) = (self.vector(destination)?, self.vector(control)?);
                let pieces = (0..16)
                    .map(|i| {
                        let byte = lane(&control, i, 8);
                        let index = Value::and(byte.clone(), Value::constant(15, 8));
                        let at = Value::binary(
                            BitOp::ShiftLeft,
                            index.zero_extend(WIDTH),
                            Value::constant(3, WIDTH),
                        );
                        let picked =
                            Value::binary(BitOp::LogicalShiftRight, table.clone(), at).truncate(8);
                        let cleared = Value::compare(
                            Comparison::UnsignedLess,
                            Value::constant(0x7f, 8),
                            byte,
                        );
                        Value::select(cleared, Value::constant(0, 8), picked)
                    })
                    .collect();
                self.put(destination, assemble(pieces, WIDTH))
            }
            (
                "pextrb" | "pextrw" | "pextrd" | "pextrq",
                [destination, source, Operand::Immediate(index)],
            ) => {
                let bits = lane_bits(mnemonic)?;
                let at = (*index as u16) & (lanes_of(bits) - 1);
                let value = lane(&self.vector(source)?, at, bits);
                let to = destination
                    .as_register()
                    .and_then(|r| self.bits_of(r))
                    .unwrap_or(bits);
                self.put(destination, value.zero_extend(to))
            }
            (
                "pinsrb" | "pinsrw" | "pinsrd" | "pinsrq",
                [destination, source, Operand::Immediate(index)],
            ) => {
                let bits = lane_bits(mnemonic)?;
                let at = (*index as u16) & (lanes_of(bits) - 1);
                let offset = at * bits;
                let field = (u128::MAX >> (128 - u32::from(bits))) << offset;
                let value = self.value(source, bits)?.truncate(bits);
                let placed = Value::binary(
                    BitOp::ShiftLeft,
                    value.zero_extend(WIDTH),
                    Value::constant(i64::from(offset), WIDTH),
                );
                let kept = Value::and(
                    self.vector(destination)?,
                    Value::wide_constant(!field, WIDTH),
                );
                self.put(destination, Value::or(kept, placed))
            }
            // The top bit of each byte, into the low 16 bits of a general register.
            ("pmovmskb", [destination, source]) => {
                let v = self.vector(source)?;
                let pieces = (0..16)
                    .map(|i| {
                        Value::binary(
                            BitOp::LogicalShiftRight,
                            lane(&v, i, 8),
                            Value::constant(7, 8),
                        )
                        .truncate(1)
                    })
                    .collect();
                let to = destination.as_register().and_then(|r| self.bits_of(r))?;
                self.put(destination, assemble(pieces, 16).zero_extend(to))
            }
            _ => None,
        }
    }

    /// `psll`, `psrl` and `psra` by an immediate or by the low 64 bits of an
    /// `xmm` register or memory. A count past the lane clears it (or, for `psra`,
    /// fills it with its sign), with no branch.
    fn lane_shift(&self, mnemonic: &str, destination: &Operand, count: &Operand) -> Option<Effect> {
        let bits = lane_bits(mnemonic)?;
        let lanes = WIDTH / bits;
        let op = match &mnemonic[..4] {
            "psll" => BitOp::ShiftLeft,
            "psrl" => BitOp::LogicalShiftRight,
            _ => BitOp::ArithmeticShiftRight,
        };
        let arithmetic = op == BitOp::ArithmeticShiftRight;
        let a = self.vector(destination)?;
        let top = i64::from(bits) - 1;
        let value = match count {
            Operand::Immediate(n) => {
                let n = *n as u64 & 0xff;
                if n < u64::from(bits) {
                    Value::lanes(LaneOp::Bit(op), lanes, a, Value::constant(n as i64, bits))
                } else if arithmetic {
                    Value::lanes(LaneOp::Bit(op), lanes, a, Value::constant(top, bits))
                } else {
                    Value::constant(0, WIDTH)
                }
            }
            _ => {
                let count = self.vector(count)?.truncate(64);
                let past = Value::compare(
                    Comparison::UnsignedLess,
                    Value::constant(top, 64),
                    count.clone(),
                );
                let amount = Value::and(count, Value::constant(top, 64)).truncate(bits);
                if arithmetic {
                    let amount = Value::select(past, Value::constant(top, bits), amount);
                    Value::lanes(LaneOp::Bit(op), lanes, a, amount)
                } else {
                    Value::select(
                        past,
                        Value::constant(0, WIDTH),
                        Value::lanes(LaneOp::Bit(op), lanes, a, amount),
                    )
                }
            }
        };
        self.put(destination, value)
    }
}
