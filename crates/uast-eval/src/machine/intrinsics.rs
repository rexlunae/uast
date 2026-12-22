//! The operations the machine lowering calls ([`Operation`]): what a
//! program with machine types does with memory and with `Fixed` integers,
//! which the evaluator's own values do not.
use super::operation::Operation;
use super::piece::Piece;
use super::scalar::{
    Scalar, arithmetic_mode_from_name, checked_binary_op_from_name, checked_unary_op_from_name,
    decode_value_type, wrap,
};
use crate::optional_value::OptionalValue;
use crate::{ErrorKind, Exception, Interpreter, Value};
use std::rc::Rc;
use uast_semantic::{ArithmeticMode, BinaryOp, UnaryOp};

impl Interpreter {
    /// Runs the machine operation `operation` on `values`.
    pub(crate) fn machine_operation(
        &mut self,
        operation: Operation,
        values: Vec<Value>,
    ) -> Result<Value, Exception> {
        let int = |this: &mut Self, i: usize| -> Result<i128, Exception> {
            match values.get(i) {
                Some(Value::Int(n)) => Ok(*n),
                Some(Value::Bool(b)) => Ok(i128::from(*b)),
                other => Err(this.error(
                    ErrorKind::Type,
                    &format!("{operation}: argument {i} is {other:?}, not an integer"),
                )),
            }
        };
        let address = |this: &mut Self, i: usize| -> Result<u64, Exception> {
            let n = int(this, i)?;
            u64::try_from(n)
                .map_err(|_| this.error(ErrorKind::Memory, &format!("{operation}: no address {n}")))
        };
        let scalar = |this: &mut Self, i: usize| -> Result<Scalar, Exception> {
            match values.get(i) {
                Some(Value::Str(s)) => Scalar::from_name(s).ok_or_else(|| {
                    this.error(ErrorKind::Type, &format!("{operation}: no scalar {s}"))
                }),
                _ => Err(this.error(ErrorKind::Type, &format!("{operation}: a scalar's name"))),
            }
        };
        // What the piece named at `i` holds, as the lowering writes it.
        let piece = |this: &mut Self, i: usize| -> Result<Piece, Exception> {
            let name = match values.get(i) {
                Some(Value::Str(s)) => s.to_string(),
                _ => String::new(),
            };
            Piece::from_name(&name)
                .ok_or_else(|| this.error(ErrorKind::Type, &format!("no scalar {name}")))
        };
        // The width and signedness a `Fixed` operation's arguments give
        // from `i`.
        let width = |this: &mut Self, i: usize| -> Result<(u16, bool), Exception> {
            let bits = int(this, i)?;
            let signed = matches!(values.get(i + 1), Some(Value::Bool(true)));
            match u16::try_from(bits) {
                Ok(bits @ 1..=128) => Ok((bits, signed)),
                _ => Err(this.error(
                    ErrorKind::Type,
                    &format!("{operation}: no integer of {bits} bits"),
                )),
            }
        };
        use Operation as O;
        Ok(match operation {
            O::Alloc => {
                let size = address(self, 0)?;
                let align = address(self, 1)?;
                Value::Int(i128::from(self.machine_allocate(size, align)?))
            }
            O::Free => {
                let at = address(self, 0)?;
                if at != 0 && !self.memory.free(at) {
                    return Err(self.error(
                        ErrorKind::Memory,
                        &format!("freeing {at:#x}, which is not the start of a live block"),
                    ));
                }
                Value::None
            }
            O::Load | O::LoadBig => {
                let kind = scalar(self, 0)?;
                let at = address(self, 1)?;
                let mut bytes = self.bytes(at, kind.size())?;
                if operation == O::LoadBig {
                    bytes.reverse();
                }
                read_scalar(kind, &bytes)
            }
            // Gives the value stored, as an assignment used as a value is.
            O::Store | O::StoreBig => {
                let kind = scalar(self, 0)?;
                let at = address(self, 1)?;
                let value = values.get(2).cloned().unwrap_or(Value::None);
                let mut bytes = self.scalar_bytes(kind, &value)?;
                if operation == O::StoreBig {
                    bytes.reverse();
                }
                self.put(at, &bytes)?;
                value
            }
            // A new block holding a scalar: a variable whose address is
            // taken.
            O::Cell => {
                let kind = scalar(self, 0)?;
                let value = values.get(1).cloned().unwrap_or(Value::None);
                let at = self.machine_allocate(kind.size(), kind.size())?;
                let bytes = self.scalar_bytes(kind, &value)?;
                self.put(at, &bytes)?;
                Value::Int(i128::from(at))
            }
            // A new block holding a copy of the `size` bytes at `from`.
            O::Clone => {
                let from = address(self, 0)?;
                let size = address(self, 1)?;
                let align = address(self, 2)?;
                let bytes = self.bytes(from, size)?;
                let at = self.machine_allocate(size, align)?;
                self.put(at, &bytes)?;
                Value::Int(i128::from(at))
            }
            // A new block of `size` zero bytes but for the parts given after
            // its size and alignment, three arguments each: an offset, a
            // scalar's name (or `c` and a size, for bytes copied from an
            // address), and the value.
            O::Build => {
                let size = address(self, 0)?;
                let align = address(self, 1)?;
                let at = self.machine_allocate(size, align)?;
                let mut i = 2;
                while i + 2 < values.len() {
                    let offset = address(self, i)?;
                    let bytes = match piece(self, i + 1)? {
                        Piece::Bytes(length) => {
                            let from = address(self, i + 2)?;
                            self.bytes(from, length)?
                        }
                        Piece::Scalar(kind) => self.scalar_bytes(kind, &values[i + 2])?,
                    };
                    self.put(at + offset, &bytes)?;
                    i += 3;
                }
                Value::Int(i128::from(at))
            }
            O::Resize => {
                let old = address(self, 0)?;
                let count = address(self, 1)?;
                let size = address(self, 2)?;
                let align = address(self, 3)?;
                let each = match piece(self, 4)? {
                    Piece::Bytes(_) => {
                        let from = address(self, 5)?;
                        self.bytes(from, size)?
                    }
                    Piece::Scalar(kind) => {
                        let value = values.get(5).cloned().unwrap_or(Value::None);
                        self.scalar_bytes(kind, &value)?
                    }
                };
                // An owner that holds the empty run holds no block: the
                // run's first block is a new one, held where the owner
                // is (an owner in memory holds it once written there).
                if old == 0 {
                    let lasting = matches!(values.get(6), Some(Value::Bool(true)));
                    let Some(total) = count.checked_mul(size) else {
                        return Err(self.error(ErrorKind::Memory, "out of addresses"));
                    };
                    let at = if lasting {
                        match self.memory.allocate_lasting(total, align) {
                            Some(at) => at,
                            None => return Err(self.error(ErrorKind::Memory, "out of addresses")),
                        }
                    } else {
                        self.machine_allocate(total, align)?
                    };
                    if each.iter().any(|byte| *byte != 0) {
                        for i in 0..count {
                            self.put(at + i * size, &each)?;
                        }
                    }
                    return Ok(Value::Int(i128::from(at)));
                }
                // A run cut shorter stays where it is: what refers to the
                // elements it keeps still does (`Vec::truncate`).
                if let Some(total) = count.checked_mul(size)
                    && self.memory.block_size(old).is_some_and(|had| total <= had)
                    && self.memory.shrink(old, total)
                {
                    return Ok(Value::Int(i128::from(old)));
                }
                // A run grown within what its block once had (reserved,
                // then cut back) stays where it is, as a `Vec` does within
                // its capacity.
                let had = self.memory.block_size(old);
                if let (Some(total), Some(had)) = (count.checked_mul(size), had)
                    && total > had
                    && self.memory.grow(old, total)
                {
                    if size > 0 && each.iter().any(|byte| *byte != 0) {
                        for i in had.div_ceil(size)..count {
                            self.put(old + i * size, &each)?;
                        }
                    }
                    return Ok(Value::Int(i128::from(old)));
                }
                let moved = count
                    .checked_mul(size)
                    .and_then(|total| self.memory.replace(old, total, align));
                let Some((at, kept)) = moved else {
                    return Err(self.error(
                        ErrorKind::Memory,
                        &format!("resizing {old:#x}, which is not the start of a live block"),
                    ));
                };
                if size > 0 && each.iter().any(|byte| *byte != 0) {
                    for i in kept.div_ceil(size)..count {
                        self.put(at + i * size, &each)?;
                    }
                }
                Value::Int(i128::from(at))
            }
            O::Repeat => {
                let count = address(self, 1)?;
                let size = address(self, 2)?;
                let align = address(self, 3)?;
                // The empty run: a block of no bytes, whose value is never
                // read.
                if count == 0 {
                    return Ok(Value::Int(i128::from(self.machine_allocate(0, align)?)));
                }
                let each = match piece(self, 4)? {
                    Piece::Bytes(_) => {
                        let from = address(self, 0)?;
                        self.bytes(from, size)?
                    }
                    Piece::Scalar(kind) => {
                        let value = values.first().cloned().unwrap_or(Value::None);
                        self.scalar_bytes(kind, &value)?
                    }
                };
                let Some(total) = count.checked_mul(size) else {
                    return Err(self.error(ErrorKind::Memory, "out of addresses"));
                };
                let at = self.machine_allocate(total, align)?;
                if each.iter().any(|byte| *byte != 0) {
                    for i in 0..count {
                        self.put(at + i * size, &each)?;
                    }
                }
                Value::Int(i128::from(at))
            }
            O::Copy => {
                let to = address(self, 0)?;
                let from = address(self, 1)?;
                let size = address(self, 2)?;
                let bytes = self.bytes(from, size)?;
                self.put(to, &bytes)?;
                Value::Int(i128::from(to))
            }
            O::Zero => {
                let at = address(self, 0)?;
                let size = address(self, 1)?;
                self.put(at, &vec![0; size as usize])?;
                Value::None
            }
            O::Wrap => {
                let bits = int(self, 1)? as u16;
                let signed = matches!(values.get(2), Some(Value::Bool(true)));
                let value = match values.first() {
                    Some(Value::Float(f)) => {
                        // Truncated; an unsigned 128-bit integer holds up
                        // to 2^128, its bits kept in the signed reading.
                        let f = f.trunc();
                        if !signed && bits >= 128 && (0.0..3.402_823_669_209_385e38).contains(&f) {
                            f as u128 as i128
                        } else if f.is_finite() && f.abs() < 1.7e38 {
                            f as i128
                        } else {
                            return Err(
                                self.error(ErrorKind::Overflow, &format!("{f} as an integer"))
                            );
                        }
                    }
                    _ => int(self, 0)?,
                };
                Value::Int(wrap(value, bits, signed))
            }
            O::ToFloat => {
                let value = int(self, 0)?;
                let (bits, signed) = width(self, 1)?;
                Value::Float(if !signed && bits >= 128 {
                    value as u128 as f64
                } else {
                    value as f64
                })
            }
            // Rounded once, straight to binary32: through binary64 a wide
            // integer would be rounded twice.
            O::ToFloat32 => {
                let value = int(self, 0)?;
                let (bits, signed) = width(self, 1)?;
                Value::Float(f64::from(if !signed && bits >= 128 {
                    value as u128 as f32
                } else {
                    value as f32
                }))
            }
            O::Narrow => {
                let value = int(self, 0)?;
                let (bits, signed) = width(self, 1)?;
                if wrap(value, bits, signed) != value || (!signed && value < 0) {
                    return Err(self.error(
                        ErrorKind::Overflow,
                        &format!(
                            "{value} does not fit a {} {bits}-bit integer",
                            if signed { "signed" } else { "unsigned" }
                        ),
                    ));
                }
                Value::Int(value)
            }
            O::Negate => {
                let a = int(self, 0)?;
                let (bits, signed) = width(self, 1)?;
                Value::Int(wrap((a as u128).wrapping_neg() as i128, bits, signed))
            }
            O::Add
            | O::Subtract
            | O::Multiply
            | O::ShiftLeft
            | O::ShiftRight
            | O::Divide
            | O::Remainder
            | O::Compare => {
                let a = int(self, 0)?;
                let b = int(self, 1)?;
                let (bits, signed) = width(self, 2)?;
                // The operands' bits: an unsigned 128-bit value above the
                // signed range is held as its signed reading.
                let mask = if bits >= 128 {
                    u128::MAX
                } else {
                    (1u128 << bits) - 1
                };
                let (ua, ub) = (a as u128 & mask, b as u128 & mask);
                let result = match operation {
                    O::Add => ua.wrapping_add(ub) as i128,
                    O::Subtract => ua.wrapping_sub(ub) as i128,
                    O::Multiply => ua.wrapping_mul(ub) as i128,
                    O::ShiftLeft | O::ShiftRight => {
                        let Some(by) = u32::try_from(b).ok().filter(|by| *by < u32::from(bits))
                        else {
                            return Err(self.error(
                                ErrorKind::Overflow,
                                &format!("a shift by {b} of a {bits}-bit integer"),
                            ));
                        };
                        match (operation, signed) {
                            (O::ShiftLeft, _) => (ua << by) as i128,
                            (_, true) => a >> by,
                            (_, false) => (ua >> by) as i128,
                        }
                    }
                    O::Compare => {
                        let order = if signed { a.cmp(&b) } else { ua.cmp(&ub) };
                        return Ok(Value::Int(order as i128));
                    }
                    _ => {
                        // The divisor the operation uses.
                        if (signed && b == 0) || (!signed && ub == 0) {
                            return Err(
                                self.error(ErrorKind::ZeroDivision, "integer division by zero")
                            );
                        }
                        match (operation, signed) {
                            (O::Divide, true) => a.wrapping_div(b),
                            (O::Divide, false) => (ua / ub) as i128,
                            (_, true) => a.wrapping_rem(b),
                            (_, false) => (ua % ub) as i128,
                        }
                    }
                };
                Value::Int(wrap(result, bits, signed))
            }
            O::CheckedBinary => {
                let op = match values.first() {
                    Some(Value::Str(s)) => checked_binary_op_from_name(s).ok_or_else(|| {
                        self.error(ErrorKind::Unsupported, &format!("checked op {s}"))
                    })?,
                    _ => {
                        return Err(
                            self.error(ErrorKind::Type, "checked_binary expects an op name")
                        );
                    }
                };
                let mode = match values.get(1) {
                    Some(Value::Str(s)) => arithmetic_mode_from_name(s).ok_or_else(|| {
                        self.error(ErrorKind::Unsupported, &format!("arithmetic mode {s}"))
                    })?,
                    _ => {
                        return Err(
                            self.error(ErrorKind::Type, "checked_binary expects a mode name")
                        );
                    }
                };
                let a = int(self, 2)?;
                let b = int(self, 3)?;
                let (bits, signed) = width(self, 4)?;
                self.eval_fixed_checked_binary(op, mode, a, b, bits, signed)?
            }
            O::CheckedUnary => {
                let op = match values.first() {
                    Some(Value::Str(s)) => checked_unary_op_from_name(s).ok_or_else(|| {
                        self.error(ErrorKind::Unsupported, &format!("checked unary op {s}"))
                    })?,
                    _ => {
                        return Err(self.error(ErrorKind::Type, "checked_unary expects an op name"));
                    }
                };
                let mode = match values.get(1) {
                    Some(Value::Str(s)) => arithmetic_mode_from_name(s).ok_or_else(|| {
                        self.error(ErrorKind::Unsupported, &format!("arithmetic mode {s}"))
                    })?,
                    _ => {
                        return Err(
                            self.error(ErrorKind::Type, "checked_unary expects a mode name")
                        );
                    }
                };
                let a = int(self, 2)?;
                let (bits, signed) = width(self, 3)?;
                self.eval_fixed_checked_unary(op, mode, a, bits, signed)?
            }
            O::TypedRaise => {
                let val = values.first().cloned().unwrap_or(Value::None);
                let ty = match values.get(1) {
                    Some(Value::Str(s)) => decode_value_type(s).ok_or_else(|| {
                        self.error(ErrorKind::Type, &format!("invalid typed_raise type {s}"))
                    })?,
                    _ => {
                        return Err(self.error(ErrorKind::Type, "typed_raise expects a type tag"));
                    }
                };
                return Err(Exception::raised_typed(val, ty));
            }
            O::Enter => Value::Int(self.memory.enter() as i128),
            O::Depth => Value::Int(self.memory.depth() as i128),
            O::Leave => {
                let depth = usize::try_from(int(self, 0)?).unwrap_or(0);
                let keep = address(self, 1)?;
                self.memory.leave(depth, (keep != 0).then_some(keep));
                Value::None
            }
            O::Persist => {
                let at = address(self, 0)?;
                self.memory.persist(at);
                Value::Int(i128::from(at))
            }
            O::Settle => {
                let at = address(self, 0)?;
                let depth = usize::try_from(int(self, 1)?).unwrap_or(0);
                if at != 0 {
                    self.memory.settle(at, depth.saturating_sub(1));
                }
                Value::Int(i128::from(at))
            }
            O::Adopt => {
                let at = address(self, 0)?;
                self.memory.adopt(at);
                Value::Int(i128::from(at))
            }
            O::Hold => {
                let at = address(self, 0)?;
                for i in 1..values.len() {
                    let part = at + address(self, i)?;
                    let held = self.pointer_at(part)?;
                    self.memory.hold(part, held);
                }
                Value::Int(i128::from(at))
            }
            O::Replace => {
                let at = address(self, 0)?;
                let value = address(self, 1)?;
                let before = self.pointer_at(at)?;
                if before != value {
                    self.memory.release(at, before);
                }
                self.put(at, &value.to_le_bytes())?;
                self.memory.hold(at, value);
                Value::Int(i128::from(value))
            }
            O::Give => {
                let to = address(self, 0)?;
                let from = address(self, 1)?;
                let size = address(self, 2)?;
                let mut parts = vec![];
                for i in 3..values.len() {
                    parts.push(address(self, i)?);
                }
                if to != from {
                    for part in &parts {
                        let before = self.pointer_at(to + part)?;
                        if before != self.pointer_at(from + part)? {
                            self.memory.release(to + part, before);
                        }
                    }
                    let bytes = self.bytes(from, size)?;
                    self.put(to, &bytes)?;
                }
                for part in parts {
                    let held = self.pointer_at(to + part)?;
                    self.memory.hold(to + part, held);
                }
                Value::Int(i128::from(to))
            }
            O::Mark => {
                let at = int(self, 0)?;
                let mark = int(self, 1)?;
                if at == 0 {
                    Value::Int(0)
                } else {
                    let marked = at.checked_add(mark).ok_or_else(|| {
                        self.error(
                            ErrorKind::Overflow,
                            &format!("{operation}: no room above {at} for {mark}"),
                        )
                    })?;
                    Value::Int(marked)
                }
            }
            O::Take => {
                let at = address(self, 0)?;
                let held = self.pointer_at(at)?;
                self.put(at, &0u64.to_le_bytes())?;
                self.memory.adopt(held);
                Value::Int(i128::from(held))
            }
            O::Element => {
                let run = address(self, 0)?;
                let index = int(self, 1)?;
                let size = address(self, 2)?;
                let at = u64::try_from(index)
                    .ok()
                    .and_then(|index| index.checked_mul(size))
                    .and_then(|offset| run.checked_add(offset))
                    .filter(|at| self.memory.together(run, *at, size));
                match at {
                    Some(at) => Value::Int(i128::from(at)),
                    None => {
                        return Err(self.error(
                            ErrorKind::Index,
                            &format!("index {index} outside the run at {run:#x}"),
                        ));
                    }
                }
            }
            O::Count => {
                let run = address(self, 0)?;
                let size = address(self, 1)?;
                if run == 0 {
                    return Ok(Value::Int(0));
                }
                let Some(held) = self.memory.block_size(run) else {
                    return Err(self.error(
                        ErrorKind::Memory,
                        &format!("counting {run:#x}, which is not the start of a live block"),
                    ));
                };
                Value::Int(i128::from(held.checked_div(size).unwrap_or(0)))
            }
            O::RunCount => {
                let run = address(self, 0)?;
                let size = address(self, 1)?;
                if run == 0 {
                    Value::Int(0)
                } else {
                    let Some(held) = self.memory.block_size(run) else {
                        return Err(self.error(
                            ErrorKind::Memory,
                            &format!("counting {run:#x}, which is not the start of a live block"),
                        ));
                    };
                    Value::Int(i128::from(held.checked_div(size).unwrap_or(0)))
                }
            }
            O::Duplicate => {
                let run = address(self, 0)?;
                let align = address(self, 1)?;
                if run == 0 {
                    return Ok(Value::Int(0));
                }
                let Some(held) = self.memory.block_size(run) else {
                    return Err(self.error(
                        ErrorKind::Memory,
                        &format!("duplicating {run:#x}, which is not the start of a live block"),
                    ));
                };
                let bytes = self.bytes(run, held)?;
                let at = self.machine_allocate(held, align)?;
                self.put(at, &bytes)?;
                Value::Int(i128::from(at))
            }
            O::Measure => {
                let run = address(self, 0)?;
                let size = address(self, 1)?;
                let within = match values.get(2) {
                    Some(_) => Some(address(self, 2)?),
                    None => None,
                };
                let mut count = 0u64;
                loop {
                    let at = count
                        .checked_mul(size)
                        .and_then(|offset| run.checked_add(offset))
                        .filter(|at| {
                            within.is_none_or(|within| count < within)
                                && size > 0
                                && self.memory.together(run, *at, size)
                        });
                    let Some(at) = at else {
                        return Err(self.error(
                            ErrorKind::Index,
                            &format!("no zero ends the run at {run:#x}"),
                        ));
                    };
                    if self.bytes(at, size)?.iter().all(|byte| *byte == 0) {
                        break Value::Int(i128::from(count));
                    }
                    count += 1;
                }
            }
            O::Index => {
                let index = int(self, 0)?;
                let length = int(self, 1)?;
                if index < 0 || index >= length {
                    return Err(self.error(
                        ErrorKind::Index,
                        &format!("index {index} outside an array of {length}"),
                    ));
                }
                Value::Int(index)
            }
            O::Malloc => {
                let size = address(self, 0)?;
                Value::Int(self.lasting(size).map_or(0, i128::from))
            }
            O::Calloc => {
                let count = address(self, 0)?;
                let size = address(self, 1)?;
                let block = count.checked_mul(size).and_then(|n| self.lasting(n));
                Value::Int(block.map_or(0, i128::from))
            }
            O::Realloc => {
                let from = address(self, 0)?;
                let size = address(self, 1)?;
                let old = if from == 0 {
                    0
                } else {
                    self.memory.lasting_size(from).ok_or_else(|| {
                        self.error(
                            ErrorKind::Memory,
                            &format!("realloc of {from:#x}, which malloc did not give"),
                        )
                    })?
                };
                // Made shorter, the memory stays where it is, as C allows
                // and allocators do: an address into what it keeps stays
                // good (`pop_back` of a vector keeps references to the
                // elements before the last).
                if from != 0 && size <= old && self.memory.shrink(from, size) {
                    return Ok(Value::Int(i128::from(from)));
                }
                // Made longer within what it once had, it grows where it
                // is, as a vector does within its capacity.
                if from != 0 && size > old && self.memory.grow(from, size) {
                    return Ok(Value::Int(i128::from(from)));
                }
                let Some(to) = self.lasting(size) else {
                    return Ok(Value::Int(0));
                };
                if from != 0 {
                    let bytes = self.bytes(from, old.min(size))?;
                    self.put(to, &bytes)?;
                    self.memory.free(from);
                }
                Value::Int(i128::from(to))
            }
            O::Release => {
                let at = address(self, 0)?;
                if at != 0 {
                    if self.memory.lasting_size(at).is_none() {
                        return Err(self.error(
                            ErrorKind::Memory,
                            &format!("freeing {at:#x}, which malloc did not give"),
                        ));
                    }
                    self.memory.free(at);
                }
                Value::None
            }
            O::Memset => {
                let at = address(self, 0)?;
                let byte = int(self, 1)? as u8;
                let size = address(self, 2)?;
                self.put(at, &vec![byte; size as usize])?;
                Value::Int(i128::from(at))
            }
            O::Memcmp => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let size = address(self, 2)?;
                let left = self.bytes(a, size)?;
                let right = self.bytes(b, size)?;
                Value::Int(left.cmp(&right) as i128)
            }
            O::Strlen => {
                let at = address(self, 0)?;
                Value::Int(self.c_string(at)?.len() as i128)
            }
            O::Strcmp => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let left = self.c_string(a)?;
                let right = self.c_string(b)?;
                Value::Int(left.cmp(&right) as i128)
            }
            O::Strncmp => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let n = address(self, 2)?;
                let mut diff = 0i128;
                for i in 0..n {
                    let la = self.bytes(a + i, 1)?[0];
                    let lb = self.bytes(b + i, 1)?[0];
                    if la != lb {
                        diff = i128::from(la) - i128::from(lb);
                        break;
                    }
                    if la == 0 {
                        break;
                    }
                }
                Value::Int(diff)
            }
            O::Strchr => {
                let s = address(self, 0)?;
                let byte = int(self, 1)? as u8;
                let bytes = self.c_string(s)?;
                let found = if byte == 0 {
                    s + bytes.len() as u64
                } else {
                    bytes
                        .iter()
                        .position(|&b| b == byte)
                        .map_or(0, |i| s + i as u64)
                };
                Value::Int(i128::from(found))
            }
            O::Strrchr => {
                let s = address(self, 0)?;
                let byte = int(self, 1)? as u8;
                let bytes = self.c_string(s)?;
                let found = if byte == 0 {
                    s + bytes.len() as u64
                } else {
                    bytes
                        .iter()
                        .rposition(|&b| b == byte)
                        .map_or(0, |i| s + i as u64)
                };
                Value::Int(i128::from(found))
            }
            O::Memchr => {
                let s = address(self, 0)?;
                let byte = int(self, 1)? as u8;
                let n = address(self, 2)?;
                let mut found = 0u64;
                for i in 0..n {
                    let Some(at) = s.checked_add(i) else {
                        return Err(self.error(
                            ErrorKind::Memory,
                            &format!("reading 1 byte past {s:#x}, address overflow"),
                        ));
                    };
                    if self.bytes(at, 1)?[0] == byte {
                        found = at;
                        break;
                    }
                }
                Value::Int(i128::from(found))
            }
            O::Strstr => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let haystack = self.c_string(a)?;
                let needle = self.c_string(b)?;
                let found = if needle.is_empty() {
                    a
                } else {
                    haystack
                        .windows(needle.len())
                        .position(|w| w == needle.as_slice())
                        .map_or(0, |i| a + i as u64)
                };
                Value::Int(i128::from(found))
            }
            O::Strpbrk => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let s = self.c_string(a)?;
                let accept = self.c_string(b)?;
                let found = s
                    .iter()
                    .position(|ch| accept.contains(ch))
                    .map_or(0, |i| a + i as u64);
                Value::Int(i128::from(found))
            }
            O::Strcpy => {
                let dst = address(self, 0)?;
                let src = address(self, 1)?;
                let mut bytes = self.c_string(src)?;
                bytes.push(0);
                self.put(dst, &bytes)?;
                Value::Int(i128::from(dst))
            }
            O::Strncpy => {
                let dst = address(self, 0)?;
                let src = address(self, 1)?;
                let n = address(self, 2)?;
                if n > 0 {
                    // Validate destination capacity up front so an oversized `n`
                    // produces a memory error instead of allocating `n` bytes.
                    if self.memory.write(dst, n).is_none() {
                        return Err(self.error(
                            ErrorKind::Memory,
                            &format!("writing {n} bytes at {dst:#x}, outside every live block"),
                        ));
                    }
                    let mut copied = Vec::new();
                    for i in 0..n {
                        let Some(at) = src.checked_add(i) else {
                            return Err(self.error(
                                ErrorKind::Memory,
                                &format!("reading 1 byte past {src:#x}, address overflow"),
                            ));
                        };
                        let b = self.bytes(at, 1)?[0];
                        copied.push(b);
                        if b == 0 {
                            break;
                        }
                    }
                    let place = self.memory.write(dst, n).expect("validated above");
                    place[..copied.len()].copy_from_slice(&copied);
                    place[copied.len()..].fill(0);
                }
                Value::Int(i128::from(dst))
            }
            O::Strcat => {
                let dst = address(self, 0)?;
                let src = address(self, 1)?;
                let dst_len = self.c_string(dst)?.len() as u64;
                let mut bytes = self.c_string(src)?;
                bytes.push(0);
                self.put(dst + dst_len, &bytes)?;
                Value::Int(i128::from(dst))
            }
            O::Strncat => {
                let dst = address(self, 0)?;
                let src = address(self, 1)?;
                let n = address(self, 2)?;
                let dst_len = self.c_string(dst)?.len() as u64;
                let mut out = Vec::new();
                for i in 0..n {
                    let Some(at) = src.checked_add(i) else {
                        return Err(self.error(
                            ErrorKind::Memory,
                            &format!("reading 1 byte past {src:#x}, address overflow"),
                        ));
                    };
                    let b = self.bytes(at, 1)?[0];
                    if b == 0 {
                        break;
                    }
                    out.push(b);
                }
                out.push(0);
                let Some(dest_at) = dst.checked_add(dst_len) else {
                    return Err(self.error(
                        ErrorKind::Memory,
                        &format!("writing past {dst:#x}, address overflow"),
                    ));
                };
                self.put(dest_at, &out)?;
                Value::Int(i128::from(dst))
            }
            O::Strspn => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let s = self.c_string(a)?;
                let accept = self.c_string(b)?;
                Value::Int(s.iter().take_while(|ch| accept.contains(ch)).count() as i128)
            }
            O::Strcspn => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let s = self.c_string(a)?;
                let reject = self.c_string(b)?;
                Value::Int(s.iter().take_while(|ch| !reject.contains(ch)).count() as i128)
            }
            O::Abort => return Err(self.error(ErrorKind::Runtime, "abort() was called")),
            O::Exit
            | O::Errno
            | O::Open
            | O::Read
            | O::Write
            | O::Close
            | O::Printf
            | O::Snprintf
            | O::Puts
            | O::ArgumentCount
            | O::ArgumentVector => return self.system_operation(operation, &values),
            O::Unsupported => {
                let what = match values.first() {
                    Some(Value::Str(s)) => s.to_string(),
                    _ => "a construct".into(),
                };
                return Err(self.error(ErrorKind::Unsupported, &what));
            }
        })
    }

    /// A block `malloc` gives: aligned for any scalar, ended only when it
    /// is freed.
    pub(super) fn lasting(&mut self, size: u64) -> Option<u64> {
        self.memory.allocate_lasting(size, 16)
    }

    /// The bytes of the zero-terminated string at `at`, without the zero.
    pub(super) fn c_string(&mut self, at: u64) -> Result<Vec<u8>, Exception> {
        self.c_string_at_most(at, None)
    }

    /// The string at `at`: its bytes up to its terminating zero, or the
    /// first `limit` of them, reading nothing past them.
    pub(super) fn c_string_at_most(
        &mut self,
        at: u64,
        limit: Option<usize>,
    ) -> Result<Vec<u8>, Exception> {
        let found = self.memory.rest(at).and_then(|rest| {
            let rest = match limit {
                Some(n) => &rest[..n.min(rest.len())],
                None => rest,
            };
            match rest.iter().position(|b| *b == 0) {
                Some(end) => Some(rest[..end].to_vec()),
                None if limit.is_some_and(|n| rest.len() == n) => Some(rest.to_vec()),
                None => None,
            }
        });
        found.ok_or_else(|| {
            self.error(
                ErrorKind::Memory,
                &format!("the string at {at:#x} has no terminating zero in its block"),
            )
        })
    }

    fn machine_allocate(&mut self, size: u64, align: u64) -> Result<u64, Exception> {
        match self.memory.allocate(size, align) {
            Some(at) => Ok(at),
            None => Err(self.error(ErrorKind::Memory, "out of addresses")),
        }
    }

    /// The address stored at `at`.
    fn pointer_at(&mut self, at: u64) -> Result<u64, Exception> {
        let bytes = self.bytes(at, 8)?;
        let mut held = [0; 8];
        held.copy_from_slice(&bytes);
        Ok(u64::from_le_bytes(held))
    }

    pub(super) fn bytes(&mut self, at: u64, length: u64) -> Result<Vec<u8>, Exception> {
        // No bytes are read from anywhere, a null pointer included, as C2y
        // defines `memcpy(p, NULL, 0)` and C libraries run it.
        if length == 0 {
            return Ok(vec![]);
        }
        match self.memory.read(at, length) {
            Some(bytes) => Ok(bytes.to_vec()),
            None => Err(self.error(
                ErrorKind::Memory,
                &format!("reading {length} bytes at {at:#x}, outside every live block"),
            )),
        }
    }

    pub(super) fn put(&mut self, at: u64, bytes: &[u8]) -> Result<(), Exception> {
        if bytes.is_empty() {
            return Ok(());
        }
        match self.memory.write(at, bytes.len() as u64) {
            Some(place) => {
                place.copy_from_slice(bytes);
                Ok(())
            }
            None => Err(self.error(
                ErrorKind::Memory,
                &format!(
                    "writing {} bytes at {at:#x}, outside every live block",
                    bytes.len()
                ),
            )),
        }
    }

    fn scalar_bytes(&mut self, kind: Scalar, value: &Value) -> Result<Vec<u8>, Exception> {
        let int = match value {
            Value::Int(n) => Some(*n),
            Value::Bool(b) => Some(i128::from(*b)),
            _ => None,
        };
        Ok(match (kind, value) {
            (Scalar::Float, Value::Float(f)) => f.to_le_bytes().to_vec(),
            (Scalar::Float, _) if int.is_some() => (int.unwrap_or(0) as f64).to_le_bytes().to_vec(),
            (Scalar::Float32, Value::Float(f)) => (*f as f32).to_le_bytes().to_vec(),
            (Scalar::Float32, _) if int.is_some() => {
                (int.unwrap_or(0) as f32).to_le_bytes().to_vec()
            }
            (Scalar::Boolean, _) if int.is_some() => vec![u8::from(int != Some(0))],
            (_, _) if int.is_some() => {
                let size = kind.size() as usize;
                int.unwrap_or(0).to_le_bytes()[..size].to_vec()
            }
            _ => {
                return Err(self.error(
                    ErrorKind::Type,
                    &format!("storing {value:?} as {}", kind.name()),
                ));
            }
        })
    }

    /// Evaluates fixed-width checked/wrapping/saturating/trapping binary arithmetic
    /// at the exact `bits` width (`1..=128`) and signedness.
    pub(crate) fn eval_fixed_checked_binary(
        &mut self,
        op: BinaryOp,
        mode: ArithmeticMode,
        raw_a: i128,
        raw_b: i128,
        bits: u16,
        signed: bool,
    ) -> Result<Value, Exception> {
        if signed {
            let (min_s, max_s) = if bits >= 128 {
                (i128::MIN, i128::MAX)
            } else {
                (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
            };
            let a = wrap(raw_a, bits, true);
            let b = wrap(raw_b, bits, true);
            if matches!(op, BinaryOp::Divide | BinaryOp::Remainder) && b == 0 {
                return match mode {
                    ArithmeticMode::Checked => Ok(Value::Opaque(Rc::new(OptionalValue(None)))),
                    _ => Err(self.error(ErrorKind::ZeroDivision, "integer division by zero")),
                };
            }
            let checked = match op {
                BinaryOp::Add => a.checked_add(b).filter(|&v| v >= min_s && v <= max_s),
                BinaryOp::Subtract => a.checked_sub(b).filter(|&v| v >= min_s && v <= max_s),
                BinaryOp::Multiply => a.checked_mul(b).filter(|&v| v >= min_s && v <= max_s),
                BinaryOp::Divide => {
                    if a == min_s && b == -1 {
                        None
                    } else {
                        Some(a / b)
                    }
                }
                BinaryOp::Remainder => {
                    if a == min_s && b == -1 {
                        None
                    } else {
                        Some(a % b)
                    }
                }
                BinaryOp::ShiftLeft => u32::try_from(b)
                    .ok()
                    .filter(|&s| s < u32::from(bits))
                    .map(|s| wrap((a as u128).wrapping_shl(s) as i128, bits, true)),
                BinaryOp::ShiftRight => u32::try_from(b)
                    .ok()
                    .filter(|&s| s < u32::from(bits))
                    .map(|s| a >> s),
                _ => {
                    return Err(self.error(
                        ErrorKind::Unsupported,
                        "unsupported checked binary operator",
                    ));
                }
            };
            match mode {
                ArithmeticMode::Checked => Ok(Value::Opaque(Rc::new(OptionalValue(
                    checked.map(Value::Int),
                )))),
                ArithmeticMode::Wrapping | ArithmeticMode::UndefinedOnOverflow => {
                    let res = match op {
                        BinaryOp::Add => wrap(a.wrapping_add(b), bits, true),
                        BinaryOp::Subtract => wrap(a.wrapping_sub(b), bits, true),
                        BinaryOp::Multiply => wrap(a.wrapping_mul(b), bits, true),
                        BinaryOp::Divide => {
                            if a == min_s && b == -1 {
                                min_s
                            } else {
                                a / b
                            }
                        }
                        BinaryOp::Remainder => {
                            if a == min_s && b == -1 {
                                0
                            } else {
                                a % b
                            }
                        }
                        BinaryOp::ShiftLeft => {
                            let s = (b as u32) % u32::from(bits);
                            wrap((a as u128).wrapping_shl(s) as i128, bits, true)
                        }
                        BinaryOp::ShiftRight => {
                            let s = (b as u32) % u32::from(bits);
                            a >> s
                        }
                        _ => unreachable!("checked above"),
                    };
                    Ok(Value::Int(res))
                }
                ArithmeticMode::Saturating => {
                    let res = match op {
                        BinaryOp::Add => match a.checked_add(b) {
                            Some(v) => v.clamp(min_s, max_s),
                            None => {
                                if b >= 0 {
                                    max_s
                                } else {
                                    min_s
                                }
                            }
                        },
                        BinaryOp::Subtract => match a.checked_sub(b) {
                            Some(v) => v.clamp(min_s, max_s),
                            None => {
                                if b < 0 {
                                    max_s
                                } else {
                                    min_s
                                }
                            }
                        },
                        BinaryOp::Multiply => match a.checked_mul(b) {
                            Some(v) => v.clamp(min_s, max_s),
                            None => {
                                if (a < 0) == (b < 0) {
                                    max_s
                                } else {
                                    min_s
                                }
                            }
                        },
                        BinaryOp::Divide => {
                            if a == min_s && b == -1 {
                                max_s
                            } else {
                                a / b
                            }
                        }
                        BinaryOp::Remainder => {
                            if a == min_s && b == -1 {
                                0
                            } else {
                                a % b
                            }
                        }
                        BinaryOp::ShiftLeft => {
                            if a == 0 {
                                0
                            } else if b < 0 {
                                return Err(self.error(
                                    ErrorKind::Overflow,
                                    "negative shift count in saturating shift",
                                ));
                            } else if b >= i128::from(bits) {
                                if a < 0 { min_s } else { max_s }
                            } else {
                                let s = b as u32;
                                let shifted = a.wrapping_shl(s);
                                if shifted >= min_s && shifted <= max_s && (shifted >> s) == a {
                                    shifted
                                } else if a < 0 {
                                    min_s
                                } else {
                                    max_s
                                }
                            }
                        }
                        BinaryOp::ShiftRight => {
                            if b < 0 {
                                return Err(self.error(
                                    ErrorKind::Overflow,
                                    "negative shift count in saturating shift",
                                ));
                            } else if b >= i128::from(bits) {
                                if a < 0 { -1 } else { 0 }
                            } else {
                                a >> (b as u32)
                            }
                        }
                        _ => unreachable!("checked above"),
                    };
                    Ok(Value::Int(res))
                }
                ArithmeticMode::Trapping => match checked {
                    Some(v) => Ok(Value::Int(v)),
                    None => Err(self.error(ErrorKind::Overflow, "arithmetic overflow")),
                },
            }
        } else {
            let mask = if bits >= 128 {
                u128::MAX
            } else {
                (1u128 << bits) - 1
            };
            let ua = (raw_a as u128) & mask;
            let ub = (raw_b as u128) & mask;
            if matches!(op, BinaryOp::Divide | BinaryOp::Remainder) && ub == 0 {
                return match mode {
                    ArithmeticMode::Checked => Ok(Value::Opaque(Rc::new(OptionalValue(None)))),
                    _ => Err(self.error(ErrorKind::ZeroDivision, "integer division by zero")),
                };
            }
            let checked: Option<u128> = match op {
                BinaryOp::Add => ua.checked_add(ub).filter(|&v| v <= mask),
                BinaryOp::Subtract => ua.checked_sub(ub),
                BinaryOp::Multiply => ua.checked_mul(ub).filter(|&v| v <= mask),
                BinaryOp::Divide => Some(ua / ub),
                BinaryOp::Remainder => Some(ua % ub),
                BinaryOp::ShiftLeft => u32::try_from(ub)
                    .ok()
                    .filter(|&s| s < u32::from(bits))
                    .map(|s| (ua << s) & mask),
                BinaryOp::ShiftRight => u32::try_from(ub)
                    .ok()
                    .filter(|&s| s < u32::from(bits))
                    .map(|s| ua >> s),
                _ => {
                    return Err(self.error(
                        ErrorKind::Unsupported,
                        "unsupported checked binary operator",
                    ));
                }
            };
            match mode {
                ArithmeticMode::Checked => Ok(Value::Opaque(Rc::new(OptionalValue(
                    checked.map(|v| Value::Int(wrap(v as i128, bits, false))),
                )))),
                ArithmeticMode::Wrapping | ArithmeticMode::UndefinedOnOverflow => {
                    let res = match op {
                        BinaryOp::Add => ua.wrapping_add(ub) & mask,
                        BinaryOp::Subtract => ua.wrapping_sub(ub) & mask,
                        BinaryOp::Multiply => ua.wrapping_mul(ub) & mask,
                        BinaryOp::Divide => ua / ub,
                        BinaryOp::Remainder => ua % ub,
                        BinaryOp::ShiftLeft => {
                            let s = (ub as u32) % u32::from(bits);
                            ua.wrapping_shl(s) & mask
                        }
                        BinaryOp::ShiftRight => {
                            let s = (ub as u32) % u32::from(bits);
                            ua.wrapping_shr(s)
                        }
                        _ => unreachable!("checked above"),
                    };
                    Ok(Value::Int(wrap(res as i128, bits, false)))
                }
                ArithmeticMode::Saturating => {
                    let res = match op {
                        BinaryOp::Add => ua.saturating_add(ub).min(mask),
                        BinaryOp::Subtract => ua.saturating_sub(ub),
                        BinaryOp::Multiply => ua.saturating_mul(ub).min(mask),
                        BinaryOp::Divide => ua / ub,
                        BinaryOp::Remainder => ua % ub,
                        BinaryOp::ShiftLeft => {
                            if ua == 0 {
                                0
                            } else if ub >= u128::from(bits) {
                                mask
                            } else {
                                let s = ub as u32;
                                ua.checked_shl(s)
                                    .filter(|&v| v <= mask && (v >> s) == ua)
                                    .unwrap_or(mask)
                            }
                        }
                        BinaryOp::ShiftRight => {
                            if ub >= u128::from(bits) {
                                0
                            } else {
                                ua >> (ub as u32)
                            }
                        }
                        _ => unreachable!("checked above"),
                    };
                    Ok(Value::Int(wrap(res as i128, bits, false)))
                }
                ArithmeticMode::Trapping => match checked {
                    Some(v) => Ok(Value::Int(wrap(v as i128, bits, false))),
                    None => Err(self.error(ErrorKind::Overflow, "arithmetic overflow")),
                },
            }
        }
    }

    /// Evaluates fixed-width checked/wrapping/saturating/trapping unary arithmetic
    /// at the exact `bits` width (`1..=128`) and signedness.
    pub(crate) fn eval_fixed_checked_unary(
        &mut self,
        op: UnaryOp,
        mode: ArithmeticMode,
        raw_a: i128,
        bits: u16,
        signed: bool,
    ) -> Result<Value, Exception> {
        if op != UnaryOp::Negate {
            return Err(self.error(ErrorKind::Unsupported, "unsupported checked unary operator"));
        }
        if signed {
            let (min_s, max_s) = if bits >= 128 {
                (i128::MIN, i128::MAX)
            } else {
                (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
            };
            let a = wrap(raw_a, bits, true);
            let checked = if a == min_s { None } else { Some(-a) };
            match mode {
                ArithmeticMode::Checked => Ok(Value::Opaque(Rc::new(OptionalValue(
                    checked.map(Value::Int),
                )))),
                ArithmeticMode::Wrapping | ArithmeticMode::UndefinedOnOverflow => {
                    Ok(Value::Int(wrap(a.wrapping_neg(), bits, true)))
                }
                ArithmeticMode::Saturating => Ok(Value::Int(checked.unwrap_or(max_s))),
                ArithmeticMode::Trapping => match checked {
                    Some(v) => Ok(Value::Int(v)),
                    None => Err(self.error(ErrorKind::Overflow, "unary negation overflow")),
                },
            }
        } else {
            let mask = if bits >= 128 {
                u128::MAX
            } else {
                (1u128 << bits) - 1
            };
            let ua = (raw_a as u128) & mask;
            let checked = if ua == 0 { Some(0u128) } else { None };
            match mode {
                ArithmeticMode::Checked => Ok(Value::Opaque(Rc::new(OptionalValue(
                    checked.map(|_| Value::Int(0)),
                )))),
                ArithmeticMode::Wrapping | ArithmeticMode::UndefinedOnOverflow => Ok(Value::Int(
                    wrap((ua.wrapping_neg() & mask) as i128, bits, false),
                )),
                ArithmeticMode::Saturating => Ok(Value::Int(0)),
                ArithmeticMode::Trapping => match checked {
                    Some(_) => Ok(Value::Int(0)),
                    None => Err(self.error(ErrorKind::Overflow, "unary negation overflow")),
                },
            }
        }
    }
}

/// The value `bytes` (little-endian) hold as `kind`.
fn read_scalar(kind: Scalar, bytes: &[u8]) -> Value {
    match kind {
        Scalar::Float => {
            let mut b = [0u8; 8];
            b.copy_from_slice(bytes);
            Value::Float(f64::from_le_bytes(b))
        }
        Scalar::Float32 => {
            let mut b = [0u8; 4];
            b.copy_from_slice(bytes);
            Value::Float(f64::from(f32::from_le_bytes(b)))
        }
        Scalar::Boolean => Value::Bool(bytes[0] != 0),
        Scalar::Pointer => {
            let mut b = [0u8; 16];
            b[..8].copy_from_slice(bytes);
            Value::Int(i128::from_le_bytes(b))
        }
        Scalar::Integer { bits, signed } => {
            let mut b = [0u8; 16];
            b[..bytes.len()].copy_from_slice(bytes);
            Value::Int(wrap(i128::from_le_bytes(b), bits, signed))
        }
    }
}
